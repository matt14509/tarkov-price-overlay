use std::{collections::{HashMap, BTreeSet}, rc::{Rc, Weak}, cell::RefCell};

use gloo_timers::callback::{Interval, Timeout};
use js_sys::{encode_uri_component, Date, Function, Math};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use web_sys::{Event, MessageEvent, Storage, WebSocket};

const PARTY_URL: &str = "wss://aquapado-party.aquapado.workers.dev";
const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
const BASE36: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const URL_KEY: &str = "tarkov.party.url";
const CODE_KEY: &str = "tarkov.party.code";
const NAME_KEY: &str = "tarkov.party.name";
const MEMBER_KEY: &str = "tarkov.party.mid";
const JOINED_KEY: &str = "tarkov.party.joinedAt";
const SHARE_KEY: &str = "tarkov.party.share";
const SHARE_QUESTS_KEY: &str = "tarkov.party.shareQ";
const QUEST_SEND_MS: f64 = 5500.0;
const ALIAS_KEY: &str = "tarkov.party.alias";
const PING_KEY: &str = "tarkov.party.pingMs";
const PING: &str = r#"{"t":"ping"}"#;
const PING_MS: u32 = 60_000;
const PONG_WAIT_MS: u32 = 10_000;
const RETRY_MAX_MS: u32 = 5 * 60_000;
const MAX_FAILS: u32 = 10;
const STABLE_MS: f64 = 60_000.0;
const IDLE_MS: f64 = 2.0 * 3600.0 * 1000.0;
const REJOIN_MS: f64 = 6.0 * 3600.0 * 1000.0;
const SEND_INTERVAL_MS: f64 = 1100.0;

fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn get(key: &str) -> Option<String> {
    storage()?.get_item(key).ok().flatten()
}

fn save(key: &str, value: Option<&str>) {
    if let Some(storage) = storage() {
        let _ = match value {
            Some(value) => storage.set_item(key, value),
            None => storage.remove_item(key),
        };
    }
}

fn remember_activity() {
    save(JOINED_KEY, Some(&Date::now().to_string()));
}

fn random_chars(alphabet: &[u8], length: usize) -> String {
    (0..length).map(|_| alphabet[(Math::random() * alphabet.len() as f64) as usize] as char).collect()
}

fn member_id() -> String {
    if let Some(mid) = get(MEMBER_KEY).filter(|mid| {
        (4..=40).contains(&mid.len()) && mid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }) {
        return mid;
    }
    let mut at = Date::now() as u64;
    let mut suffix = [b'0'; 4];
    for digit in suffix.iter_mut().rev() {
        *digit = BASE36[(at % 36) as usize];
        at /= 36;
    }
    let suffix = String::from_utf8_lossy(&suffix);
    let mid = format!("m{}{suffix}", random_chars(BASE36, 8));
    save(MEMBER_KEY, Some(&mid));
    mid
}

#[wasm_bindgen]
pub fn party_default_name() -> String {
    let mid = member_id();
    format!("Player-{}", mid[mid.len() - 4..].to_ascii_uppercase())
}

fn clean_code(code: &str) -> String {
    code.chars().flat_map(char::to_uppercase).filter(char::is_ascii_alphanumeric).take(6).collect()
}

fn valid_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|byte| ALPHABET.contains(&byte))
}

fn clean_name(name: &str) -> String {
    name.chars().filter(|&ch| !(ch <= '\u{1f}' || ch == '\u{7f}')).take(16).collect()
}

fn effective_name(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() { party_default_name() } else { name.to_owned() }
}

#[derive(Clone, Serialize, Deserialize)]
struct Identity {
    mid: String,
    color: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Position {
    map: String,
    x: f64,
    z: f64,
    yaw: f64,
    at: f64,
}

impl Position {
    fn valid(&self) -> bool {
        [self.x, self.z, self.yaw, self.at].into_iter().all(f64::is_finite)
    }
}

#[derive(Clone, Deserialize)]
struct Member {
    mid: String,
    name: String,
    color: String,
    last: Option<Position>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct QuestList {
    m: String,
    s: Vec<String>,
}

impl QuestList {
    fn clean(self) -> Option<Self> {
        if !matches!(self.m.as_str(), "regular" | "pve") { return None; }
        let ids: BTreeSet<_> = self.s.into_iter().filter(|id| id.len() == 24 && id.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))).collect();
        Some(Self { m: self.m, s: ids.into_iter().take(60).collect() })
    }

    fn frame(&self) -> Option<String> {
        #[derive(Serialize)]
        struct Frame<'a> { t: &'static str, m: &'a str, s: &'a [String] }
        serde_json::to_string(&Frame { t: "q", m: &self.m, s: &self.s }).ok()
    }
}

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum ServerMessage {
    Hello {
        you: Option<Identity>,
        #[serde(default)]
        members: Vec<Member>,
    },
    Join { mid: String, name: String, color: String },
    Leave { mid: String },
    Q { mid: String, #[serde(flatten)] quests: QuestList },
    Pos { mid: String, name: String, color: String, #[serde(flatten)] position: Position },
    Full,
}

#[derive(Clone)]
struct Friend {
    mid: String,
    name: String,
    color: String,
    online: bool,
    position: Option<Position>,
    received_at: Option<f64>,
}

#[derive(Serialize)]
struct FriendView<'a> {
    mid: &'a str,
    name: &'a str,
    color: &'a str,
    online: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    orig: Option<&'a str>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    position: Option<&'a Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rx: Option<f64>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status { Off, Connecting, On, Full, Error, Paused }

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Pause { Fail, Idle, Server }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot<'a> {
    code: Option<&'a str>,
    name: &'a str,
    share: bool,
    status: Status,
    pause_why: Option<Pause>,
    me: Option<&'a Identity>,
    friends: Vec<FriendView<'a>>,
    share_quests: bool,
    friend_quests: &'a HashMap<String, QuestList>,
}

struct Connection {
    socket: WebSocket,
    opened_at: Option<f64>,
    full: bool,
    _open: Closure<dyn FnMut(Event)>,
    _close: Closure<dyn FnMut(Event)>,
    _message: Closure<dyn FnMut(MessageEvent)>,
}

impl Connection {
    fn detach(&self) {
        self.socket.set_onopen(None);
        self.socket.set_onclose(None);
        self.socket.set_onmessage(None);
    }
}

struct State {
    code: Option<String>,
    name: String,
    share: bool,
    status: Status,
    pause_why: Option<Pause>,
    me: Option<Identity>,
    friends: Vec<Friend>,
    aliases: HashMap<String, String>,
    connected_name: String,
    remote_off: bool,
    connection: Option<Connection>,
    generation: u64,
    retry_timer: Option<Timeout>,
    ping: Option<Interval>,
    pong: Option<Timeout>,
    flush: Option<Timeout>,
    pending: Option<String>,
    last_sent: f64,
    share_quests: bool,
    my_quests: Option<QuestList>,
    friend_quests: HashMap<String, QuestList>,
    quest_sent: Option<QuestList>,
    quest_at: f64,
    quest_force: bool,
    quest_timer: Option<Timeout>,
    last_active: f64,
    retries: u32,
    failures: u32,
}

impl State {
    fn persisted(remote_off: bool) -> Self {
        Self {
            code: None,
            name: get(NAME_KEY).unwrap_or_default(),
            share: get(SHARE_KEY).as_deref() != Some("0"),
            status: Status::Off,
            pause_why: None,
            me: None,
            friends: Vec::new(),
            aliases: get(ALIAS_KEY).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default(),
            connected_name: String::new(),
            remote_off,
            connection: None,
            generation: 0,
            retry_timer: None,
            ping: None,
            pong: None,
            flush: None,
            pending: None,
            last_sent: 0.0,
            share_quests: get(SHARE_QUESTS_KEY).as_deref() != Some("0"),
            my_quests: None,
            friend_quests: HashMap::new(),
            quest_sent: None,
            quest_at: 0.0,
            quest_force: false,
            quest_timer: None,
            last_active: Date::now(),
            retries: 0,
            failures: 0,
        }
    }

    fn snapshot(&self) -> Snapshot<'_> {
        Snapshot {
            code: self.code.as_deref(),
            name: &self.name,
            share: self.share,
            status: self.status,
            pause_why: self.pause_why,
            me: self.me.as_ref(),
            friends: self.friends.iter().map(|friend| {
                let alias = self.aliases.get(&friend.mid).filter(|name| !name.is_empty());
                FriendView {
                    mid: &friend.mid,
                    name: alias.map_or(friend.name.as_str(), String::as_str),
                    color: &friend.color,
                    online: friend.online,
                    orig: alias.map(|_| friend.name.as_str()),
                    position: friend.position.as_ref(),
                    rx: friend.received_at,
                }
            }).collect(),
            share_quests: self.share_quests,
            friend_quests: &self.friend_quests,
        }
    }

    fn reset_retry(&mut self) {
        self.retries = 0;
        self.failures = 0;
        self.last_active = Date::now();
    }

    fn pause(&mut self, reason: Pause) {
        self.pause_why = Some(reason);
        self.status = Status::Paused;
    }

    fn stop_socket(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.retry_timer = None;
        self.flush = None;
        self.pending = None;
        self.quest_timer = None;
        self.quest_sent = None;
        self.quest_at = 0.0;
        self.quest_force = false;
        self.friend_quests.clear();
        self.ping = None;
        self.pong = None;
        if let Some(connection) = self.connection.take() {
            connection.detach();
            let _ = connection.socket.close_with_code(1000);
        }
    }
}

struct Client {
    state: RefCell<State>,
    on_snapshot: Function,
    on_count: Function,
    on_hello: Function,
    ident_query: Function,
}

impl Client {
    fn publish(&self) {
        let value = {
            let state = self.state.borrow();
            state.snapshot().serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        };
        if let Ok(value) = value {
            let _ = self.on_snapshot.call1(&JsValue::UNDEFINED, &value);
        }
    }

    fn count(&self, key: &str) {
        let _ = self.on_count.call1(&JsValue::UNDEFINED, &JsValue::from_str(key));
    }

    fn connect(self: &Rc<Self>) {
        let (code, generation, name) = {
            let mut state = self.state.borrow_mut();
            state.stop_socket();
            let Some(code) = state.code.clone() else { return };
            if state.remote_off {
                state.pause(Pause::Server);
                drop(state);
                self.publish();
                return;
            }
            state.pause_why = None;
            state.status = Status::Connecting;
            let name = effective_name(&state.name);
            state.connected_name.clone_from(&name);
            (code, state.generation, name)
        };
        self.publish();
        let base = get(URL_KEY).filter(|base| !base.is_empty()).unwrap_or_else(|| PARTY_URL.to_owned());
        let base = base.strip_suffix('/').unwrap_or(&base);
        let ident = self.ident_query.call0(&JsValue::UNDEFINED).ok()
            .and_then(|value| value.as_string()).unwrap_or_default();
        let name = encode_uri_component(&name).as_string().unwrap_or_default();
        let mid = encode_uri_component(&member_id()).as_string().unwrap_or_default();
        let url = format!("{base}/room/{code}?name={name}&mid={mid}{ident}");
        let socket = match WebSocket::new(&url) {
            Ok(socket) => socket,
            Err(_) => {
                self.state.borrow_mut().status = Status::Error;
                self.publish();
                return;
            }
        };
        let weak = Rc::downgrade(self);
        let open = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Some(client) = weak.upgrade() { client.opened(generation) }
        });
        let weak = Rc::downgrade(self);
        let close = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Some(client) = weak.upgrade() { client.lost(generation) }
        });
        let weak = Rc::downgrade(self);
        let message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            if let Some(client) = weak.upgrade() { client.message(generation, event.data().as_string()) }
        });
        socket.set_onopen(Some(open.as_ref().unchecked_ref()));
        socket.set_onclose(Some(close.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
        self.state.borrow_mut().connection = Some(Connection {
            socket,
            opened_at: None,
            full: false,
            _open: open,
            _close: close,
            _message: message,
        });
    }

    fn opened(self: &Rc<Self>, generation: u64) {
        let mut state = self.state.borrow_mut();
        if state.generation != generation { return }
        let Some(connection) = state.connection.as_mut() else { return };
        connection.opened_at = Some(Date::now());
        let every = get(PING_KEY).and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(PING_MS as f64)
            .clamp(2000.0, PING_MS as f64) as u32;
        let weak = Rc::downgrade(self);
        state.ping = Some(Interval::new(every, move || {
            if let Some(client) = weak.upgrade() { client.ping(generation) }
        }));
    }

    fn ping(self: &Rc<Self>, generation: u64) {
        let mut state = self.state.borrow_mut();
        if state.generation != generation { return }
        let Some(connection) = state.connection.as_ref() else { return };
        let _ = connection.socket.send_with_str(PING);
        if state.pong.is_none() {
            let weak = Rc::downgrade(self);
            state.pong = Some(Timeout::new(PONG_WAIT_MS, move || {
                let Some(client) = weak.upgrade() else { return };
                {
                    let state = client.state.borrow();
                    if state.generation != generation { return }
                    let Some(connection) = state.connection.as_ref() else { return };
                    connection.detach();
                    let _ = connection.socket.close_with_code_and_reason(4003, "no pong");
                }
                client.lost(generation);
            }));
        }
    }

    fn lost(self: &Rc<Self>, generation: u64) {
        let count = {
            let mut state = self.state.borrow_mut();
            if state.generation != generation { return }
            let Some(connection) = state.connection.take() else { return };
            connection.detach();
            state.ping = None;
            state.pong = None;
            state.flush = None;
            state.pending = None;
            if connection.full {
                state.code = None;
                save(CODE_KEY, None);
                None
            } else if state.code.is_some() {
                let now = Date::now();
                if connection.opened_at.is_some_and(|opened| now - opened > STABLE_MS) {
                    state.failures = 0;
                    state.retries = 0;
                }
                state.failures += 1;
                let pause = if state.remote_off {
                    Some(Pause::Server)
                } else if state.failures >= MAX_FAILS {
                    Some(Pause::Fail)
                } else if now - state.last_active > IDLE_MS {
                    Some(Pause::Idle)
                } else {
                    None
                };
                if let Some(pause) = pause {
                    state.pause(pause);
                    Some("prg")
                } else {
                    state.status = Status::Connecting;
                    let delay = RETRY_MAX_MS.min(2000 * (1 << state.retries));
                    state.retries = (state.retries + 1).min(8);
                    let weak = Rc::downgrade(self);
                    state.retry_timer = Some(Timeout::new(delay, move || {
                        let Some(client) = weak.upgrade() else { return };
                        if client.state.borrow().generation == generation {
                            client.connect();
                        }
                    }));
                    Some("prx")
                }
            } else {
                None
            }
        };
        self.publish();
        if let Some(count) = count {
            self.count(count);
        }
    }

    fn message(self: &Rc<Self>, generation: u64, message: Option<String>) {
        let on_hello;
        let on_join;
        let received_position;
        {
            let mut state = self.state.borrow_mut();
            if state.generation != generation || state.connection.is_none() { return }
            state.pong = None; // Any application frame acknowledges the heartbeat, including pong.
            let Some(message) = message.and_then(|message| serde_json::from_str(&message).ok()) else { return };
            on_hello = matches!(message, ServerMessage::Hello { .. });
            on_join = matches!(message, ServerMessage::Join { .. });
            received_position = matches!(message, ServerMessage::Pos { .. });
            match message {
                ServerMessage::Hello { you, members } => {
                    state.status = Status::On;
                    state.me = you;
                    state.friend_quests.clear();
                    state.quest_sent = None;
                    state.quest_at = 0.0;
                    remember_activity();
                    state.friends = members.into_iter().map(|member| Friend {
                        mid: member.mid,
                        name: member.name,
                        color: member.color,
                        online: true,
                        position: member.last,
                        received_at: None,
                    }).collect();
                }
                ServerMessage::Join { mid, name, color } => {
                    let position = state.friends.iter().find(|friend| friend.mid == mid)
                        .and_then(|friend| friend.position.clone());
                    state.friends.retain(|friend| friend.mid != mid);
                    state.friends.push(Friend { mid, name, color, online: true, position, received_at: None });
                }
                ServerMessage::Leave { mid } => {
                    state.friend_quests.remove(&mid);
                    for friend in &mut state.friends {
                        if friend.mid == mid { friend.online = false; }
                    }
                }
                ServerMessage::Q { mid, quests } => {
                    if state.friends.iter().any(|friend| friend.mid == mid && friend.online) {
                        if let Some(quests) = quests.clean() { state.friend_quests.insert(mid, quests); }
                    }
                }
                ServerMessage::Pos { mid, name, color, position } => {
                    if !position.valid() { return }
                    let now = Date::now();
                    state.last_active = now;
                    remember_activity();
                    state.friends.retain(|friend| friend.mid != mid);
                    state.friends.push(Friend { mid, name, color, online: true, position: Some(position), received_at: Some(now) });
                }
                ServerMessage::Full => {
                    if let Some(connection) = state.connection.as_mut() { connection.full = true }
                    state.status = Status::Full;
                }
            }
        }
        self.publish();
        if on_hello || on_join { self.push_quests(true); }
        if on_hello {
            let _ = self.on_hello.call0(&JsValue::UNDEFINED);
        }
        if received_position {
            self.count("pr");
        }
    }

    fn push_quests(self: &Rc<Self>, force: bool) {
        let mut state = self.state.borrow_mut();
        state.quest_force |= force;
        if !matches!(state.status, Status::On) || !state.connection.as_ref().is_some_and(|connection| connection.socket.ready_state() == WebSocket::OPEN) { return; }
        let list = if state.share_quests {
            state.my_quests.clone()
        } else {
            state.quest_sent.as_ref().filter(|list| !list.s.is_empty()).map(|list| QuestList { m: list.m.clone(), s: Vec::new() })
        };
        let Some(list) = list else { return; };
        if !state.quest_force && state.quest_sent.as_ref() == Some(&list) { return; }
        let wait = state.quest_at + QUEST_SEND_MS - Date::now();
        if wait > 0.0 {
            if state.quest_timer.is_none() {
                let weak = Rc::downgrade(self);
                let generation = state.generation;
                state.quest_timer = Some(Timeout::new(wait.ceil() as u32, move || {
                    if let Some(client) = weak.upgrade() {
                        if client.state.borrow().generation != generation { return; }
                        client.state.borrow_mut().quest_timer = None;
                        client.push_quests(false);
                    }
                }));
            }
            return;
        }
        state.quest_timer = None;
        let sent = list.frame().is_some_and(|message| state.connection.as_ref().is_some_and(|connection| connection.socket.send_with_str(&message).is_ok()));
        if sent {
            state.quest_sent = Some(list);
            state.quest_at = Date::now();
            state.quest_force = false;
            drop(state);
            self.count("pqs");
        }
    }

    fn flush(&self, generation: u64) {
        let sent = {
            let mut state = self.state.borrow_mut();
            if state.generation != generation { return }
            state.flush = None;
            let Some(message) = state.pending.take() else { return };
            let Some(connection) = state.connection.as_ref() else { return };
            if connection.socket.ready_state() != WebSocket::OPEN { return }
            if connection.socket.send_with_str(&message).is_ok() {
                state.last_sent = Date::now();
                state.last_active = state.last_sent;
                true
            } else {
                false
            }
        };
        if sent {
            self.count("ps");
        }
    }

    fn join(self: &Rc<Self>, code: &str, created: bool) -> bool {
        let code = clean_code(code);
        if !valid_code(&code) { return false }
        save(CODE_KEY, Some(&code));
        remember_activity();
        {
            let mut state = self.state.borrow_mut();
            state.code = Some(code);
            state.friends.clear();
            state.reset_retry();
        }
        self.count(if created { "pc" } else { "pj" });
        self.connect();
        true
    }
}

#[wasm_bindgen]
pub struct PartySession {
    client: Rc<Client>,
}

impl Drop for PartySession {
    fn drop(&mut self) {
        self.client.state.borrow_mut().stop_socket();
    }
}

#[wasm_bindgen]
impl PartySession {
    pub fn create(&self) -> bool {
        self.client.join(&random_chars(ALPHABET, 6), true)
    }

    pub fn join(&self, code: &str) -> bool {
        self.client.join(code, false)
    }

    pub fn leave(&self) {
        {
            let mut state = self.client.state.borrow_mut();
            state.stop_socket();
            state.code = None;
            state.status = Status::Off;
            state.pause_why = None;
            state.me = None;
            state.friends.clear();
        }
        save(CODE_KEY, None);
        save(JOINED_KEY, None);
        self.client.publish();
    }

    pub fn resume(&self) {
        {
            let mut state = self.client.state.borrow_mut();
            if state.code.is_none() { return }
            state.reset_retry();
        }
        self.client.connect();
    }

    pub fn set_remote_off(&self, off: bool) {
        let changed = {
            let mut state = self.client.state.borrow_mut();
            if state.remote_off == off { return }
            state.remote_off = off;
            if off && state.code.is_some() {
                state.stop_socket();
                state.pause(Pause::Server);
                true
            } else {
                false
            }
        };
        if changed { self.client.publish() }
    }

    pub fn set_name(&self, name: &str) {
        let name = clean_name(name);
        save(NAME_KEY, Some(&name));
        self.client.state.borrow_mut().name = name;
        self.client.publish();
    }

    pub fn apply_name(&self) {
        {
            let mut state = self.client.state.borrow_mut();
            if state.code.is_none() || state.connected_name == effective_name(&state.name) { return }
            state.retries = 0;
        }
        self.client.connect();
    }

    pub fn set_alias(&self, mid: &str, alias: &str) {
        {
            let mut state = self.client.state.borrow_mut();
            let alias = clean_name(alias);
            if alias.trim().is_empty() {
                state.aliases.remove(mid);
            } else {
                state.aliases.insert(mid.to_owned(), alias.trim().to_owned());
            }
            if let Ok(value) = serde_json::to_string(&state.aliases) {
                save(ALIAS_KEY, Some(&value));
            }
        }
        self.client.publish();
    }

    pub fn set_share(&self, share: bool) {
        self.client.state.borrow_mut().share = share;
        save(SHARE_KEY, Some(if share { "1" } else { "0" }));
        self.client.publish();
    }

    pub fn set_my_quests(&self, value: JsValue) {
        self.client.state.borrow_mut().my_quests = serde_wasm_bindgen::from_value::<QuestList>(value).ok().and_then(QuestList::clean);
        self.client.push_quests(false);
    }

    pub fn set_share_quests(&self, share: bool) {
        self.client.state.borrow_mut().share_quests = share;
        save(SHARE_QUESTS_KEY, Some(if share { "1" } else { "0" }));
        self.client.publish();
        self.client.push_quests(false);
    }

    pub fn send_pos(&self, map: &str, x: f64, z: f64, yaw: f64, at: f64) -> bool {
        if map.is_empty() || ![x, z, yaw, at].into_iter().all(f64::is_finite) { return false }
        #[derive(Serialize)]
        struct Frame {
            t: &'static str,
            #[serde(flatten)]
            position: Position,
        }
        let round = |x: f64| x.round_ties_even();
        // Math.round resolves ties toward positive infinity.
        let round = |x: f64| if x.fract().abs() == 0.5 { x.ceil() } else { round(x) };
        let map = String::from_utf16_lossy(&map.encode_utf16().take(40).collect::<Vec<_>>());
        let message = Frame {
            t: "pos",
            position: Position {
                map,
                x: round(x * 100.0) / 100.0,
                z: round(z * 100.0) / 100.0,
                yaw: round(yaw * 1000.0) / 1000.0,
                at: round(at),
            },
        };
        if !message.position.valid() { return false }
        let Ok(message) = serde_json::to_string(&message) else { return false };
        let generation = {
            let mut state = self.client.state.borrow_mut();
            if !state.share || !state.connection.as_ref().is_some_and(|connection| connection.socket.ready_state() == WebSocket::OPEN) {
                return false;
            }
            state.pending = Some(message);
            let wait = state.last_sent + SEND_INTERVAL_MS - Date::now();
            if wait > 0.0 {
                if state.flush.is_none() {
                    let weak: Weak<Client> = Rc::downgrade(&self.client);
                    let generation = state.generation;
                    state.flush = Some(Timeout::new(wait.ceil() as u32, move || {
                        if let Some(client) = weak.upgrade() { client.flush(generation) }
                    }));
                }
                return true;
            }
            state.generation
        };
        self.client.flush(generation);
        true
    }
}

#[wasm_bindgen]
pub fn party_start(
    on_snapshot: Function,
    on_count: Function,
    on_hello: Function,
    ident_query: Function,
    remote_off: bool,
) -> PartySession {
    let client = Rc::new(Client {
        state: RefCell::new(State::persisted(remote_off)),
        on_snapshot,
        on_count,
        on_hello,
        ident_query,
    });
    let saved_code = get(CODE_KEY);
    let joined_at = get(JOINED_KEY).and_then(|value| value.parse::<f64>().ok()).unwrap_or(0.0);
    if let Some(code) = saved_code {
        if valid_code(&code) && Date::now() - joined_at < REJOIN_MS {
            client.state.borrow_mut().code = Some(code);
            client.connect();
        } else {
            save(CODE_KEY, None);
            client.publish();
        }
    } else {
        client.publish();
    }
    PartySession { client }
}
