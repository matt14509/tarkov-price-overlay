use gloo_timers::callback::{Interval, Timeout};
use js_sys::{Date, Promise};
use serde::{Deserialize, Serialize};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{HtmlInputElement, HtmlTextAreaElement};
use yew::prelude::*;

use crate::panels::{act, emit, label, Props};

const ROOM_ALPHABET: &str = "23456789ABCDEFGHJKMNPQRSTUVWXYZ";

#[derive(Clone, PartialEq, Deserialize)]
struct MapName {
    id: String,
    name: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Member {
    mid: String,
    name: String,
    orig: Option<String>,
    color: String,
    online: bool,
    at: Option<f64>,
    map: Option<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Badge {
    color: String,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuestSharingData {
    can_export: bool,
    mode: String,
    show: bool,
    shares: Vec<QuestShare>,
    #[serde(default)]
    share_live: bool,
    #[serde(default)]
    recommendations: Vec<QuestRecommendation>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct QuestRecommendation {
    id: String,
    name: String,
    shared: usize,
    quests: Vec<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct QuestShare {
    id: String,
    name: String,
    color: String,
    map: String,
    mode: String,
    count: usize,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    t: crate::panels::Text,
    name: String,
    default_name: String,
    code: Option<String>,
    status: String,
    pause_why: Option<String>,
    share: bool,
    me: Option<Badge>,
    friends: Vec<Member>,
    maps: Vec<MapName>,
    map_id: Option<String>,
    quests: Option<QuestSharingData>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Name { value: String },
    ApplyName,
    Alias { id: String, value: String },
    Create,
    Join { code: String },
    Leave,
    Copy,
    Resume,
    Share { enabled: bool },
    ShowQuests { enabled: bool },
    ShareLiveQuests { enabled: bool },
    PickQuestMap { id: String },
    ExportQuests,
    CopyQuests { code: String },
    ImportQuests { code: String },
    RemoveQuests { id: String },
}

#[derive(Clone, PartialEq)]
struct Alias {
    mid: String,
    value: String,
}

fn normalize(code: &str) -> String {
    code.chars().flat_map(char::to_uppercase).filter(char::is_ascii_alphanumeric).take(6).collect()
}

fn badge_color(value: &str) -> &str {
    if value.strip_prefix('#').is_some_and(|digits| matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())) || (!value.is_empty() && value.bytes().all(|byte| byte.is_ascii_alphabetic())) {
        return value;
    }
    "currentColor"
}

fn member_status(member: &Member, room: &Room, now: f64) -> String {
    let t = &room.t;
    if !member.online {
        return label(t, "partyOffline");
    }
    let Some(at) = member.at else {
        return label(t, "partyNoPos");
    };
    if member.map.is_none() || member.map != room.map_id {
        let name = member.map.as_deref().map_or("?", |id| room.maps.iter().find(|map| map.id == id).map_or(id, |map| map.name.as_str()));
        return label(t, "partyOtherMap").replacen("{map}", name, 1);
    }
    let seconds = ((now - at) / 1000.0).floor().max(0.0);
    let (key, fallback, value) = if seconds < 60.0 { ("partyAgoSec", "{n}s", seconds) } else if seconds < 3600.0 { ("radarAgoMin", "{n}m", (seconds / 60.0).floor()) } else { ("radarAgoHour", "{n}h", (seconds / 3600.0).floor()) };
    t.get(key).map_or(fallback, String::as_str).replacen("{n}", &value.to_string(), 1)
}

fn button(props: &Props<Room>, action: Action, key: &str) -> Html {
    let callback = props.action.clone();
    let click = Callback::from(move |_| emit(&callback, action.clone()));
    html! { <button type="button" onclick={click}>{ label(&props.data.t, key) }</button> }
}

#[function_component]
pub fn PartyPanel(props: &Props<Room>) -> Html {
    let code_in = use_state(String::new);
    let bad_code = use_state(|| false);
    let copied = use_state(|| false);
    let edit = use_state(|| None::<Alias>);
    let clock = use_state(Date::now);
    {
        let clock = clock.clone();
        use_effect_with((), move |_| {
            let interval = Interval::new(5000, move || clock.set(Date::now()));
            move || drop(interval)
        });
    }
    let t = &props.data.t;
    let write_name = {
        let callback = props.action.clone();
        Callback::from(move |event: InputEvent| emit(&callback, Action::Name { value: event.target_unchecked_into::<HtmlInputElement>().value() }))
    };
    let apply_name = {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, Action::ApplyName))
    };
    let name_key = {
        let callback = props.action.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Enter" {
                emit(&callback, Action::ApplyName);
                let _ = event.target_unchecked_into::<HtmlInputElement>().blur();
            }
        })
    };
    let write_code = {
        let code_in = code_in.clone();
        Callback::from(move |event: InputEvent| code_in.set(normalize(&event.target_unchecked_into::<HtmlInputElement>().value())))
    };
    let join = {
        let callback = props.action.clone();
        let code_in = code_in.clone();
        let bad_code = bad_code.clone();
        Callback::from(move |()| {
            let code = normalize(&code_in);
            if code.len() != 6 || !code.chars().all(|character| ROOM_ALPHABET.contains(character)) {
                bad_code.set(true);
                return;
            }
            bad_code.set(false);
            emit(&callback, Action::Join { code });
            code_in.set(String::new());
        })
    };
    let code_key = {
        let join = join.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Enter" {
                join.emit(());
            }
        })
    };
    let copy = {
        let callback = props.action.clone();
        let copied = copied.clone();
        Callback::from(move |_| {
            if let Ok(result) = act(&callback, Action::Copy) {
                let copied = copied.clone();
                spawn_local(async move {
                    if JsFuture::from(Promise::resolve(&result)).await.ok().and_then(|value| value.as_bool()) == Some(true) {
                        copied.set(true);
                        Timeout::new(1500, move || copied.set(false)).forget();
                    }
                });
            }
        })
    };
    let share = {
        let callback = props.action.clone();
        Callback::from(move |event: Event| emit(&callback, Action::Share { enabled: event.target_unchecked_into::<HtmlInputElement>().checked() }))
    };
    let room = &props.data;
    let code = room.code.as_ref().filter(|code| !code.is_empty());
    html! {
        <div class="party">
            <div class="party-row">
                <b>{ label(t, "partyTitle") }</b>
                <span class="party-name-lbl">{ label(t, "partyMyName") }</span>
                <input type="text" value={room.name.clone()} placeholder={room.default_name.clone()} maxlength="16" oninput={write_name} onblur={apply_name} onkeydown={name_key}
                    aria-label={label(t, "partyMyName")} title={label(t, if code.is_some() { "partyNameLiveHint" } else { "partyNamePh" })} />
            </div>
            if let Some(code) = code {
                <div class="party-hint">{ label(t, "partyNameLiveShort") }</div>
                <div class="party-row">
                    <span class="party-note">{ label(t, "partyRoom") }</span>
                    <span class="party-code">{ code }</span>
                    <button type="button" onclick={copy}>{ label(t, if *copied { "partyCopied" } else { "partyCopy" }) }</button>
                    { button(props, Action::Leave, "partyLeave") }
                    if room.status == "connecting" {
                        <span class="party-warn">{ label(t, "partyConnecting") }</span>
                    }
                    if room.status == "error" {
                        <span class="party-warn">{ label(t, "partyError") }</span>
                    }
                    if room.status == "paused" {
                        <span class="party-warn">{ label(t, match room.pause_why.as_deref() { Some("server") => "partyPausedServer", Some("idle") => "partyPausedIdle", _ => "partyPausedFail" }) }</span>
                        { button(props, Action::Resume, "partyRetry") }
                    }
                </div>
                <label class="radar-chk"><input type="checkbox" checked={room.share} onchange={share} />{ " " }{ label(t, "partyShare") }</label>
                if let Some(me) = &room.me {
                    <div class="party-mem">
                        <span class="party-dot" style={format!("background: {}", badge_color(&me.color))} />
                        { " " }{ if room.name.trim().is_empty() { room.default_name.as_str() } else { room.name.trim() } }{ format!(" ({})", label(t, "partyMe")) }
                    </div>
                }
                if room.friends.is_empty() && room.status == "on" {
                    <div class="party-note">{ label(t, "partyNoMembers") }</div>
                }
                {for room.friends.iter().map(|member| member_row(props, member, &edit, *clock))}
                if let Some(quests) = &room.quests {
                    <QuestSharing key={format!("{code}/{}/{}", room.map_id.as_deref().unwrap_or_default(), quests.mode)}
                        data={room.clone()} action={props.action.clone()} />
                }
            } else {
                <div class="party-row">
                    { button(props, Action::Create, "partyCreate") }
                    <input type="text" class="code" value={(*code_in).clone()} placeholder={label(t, "partyCodePh")} maxlength="8" oninput={write_code} onkeydown={code_key} aria-label={label(t, "partyCodePh")} />
                    <button type="button" onclick={join.reform(|_: MouseEvent| ())}>{ label(t, "partyJoin") }</button>
                    if *bad_code {
                        <span class="party-warn">{ label(t, "partyBadCode") }</span>
                    }
                    if room.status == "full" {
                        <span class="party-warn">{ label(t, "partyFull") }</span>
                    }
                </div>
            }
            <div class="party-note">{ label(t, "partyNote") }</div>
        </div>
    }
}

#[function_component]
fn QuestSharing(props: &Props<Room>) -> Html {
    let exported = use_state(String::new);
    let received = use_state(String::new);
    let feedback = use_state(|| None::<(&'static str, bool)>);
    let t = &props.data.t;
    let Some(quests) = &props.data.quests else {
        return Html::default();
    };
    let connected = props.data.status == "on";

    let export = {
        let callback = props.action.clone();
        let exported = exported.clone();
        let feedback = feedback.clone();
        Callback::from(move |_| {
            let code = act(&callback, Action::ExportQuests).ok().and_then(|value| value.as_string());
            feedback.set(code.is_none().then_some(("partyQuestExportError", true)));
            exported.set(code.unwrap_or_default());
        })
    };
    let copy = {
        let callback = props.action.clone();
        let exported = exported.clone();
        let feedback = feedback.clone();
        Callback::from(move |_| {
            let result = act(&callback, Action::CopyQuests { code: (*exported).clone() });
            let feedback = feedback.clone();
            spawn_local(async move {
                let ok = if let Ok(result) = result {
                    JsFuture::from(Promise::resolve(&result)).await.ok().and_then(|value| value.as_bool()) == Some(true)
                } else {
                    false
                };
                feedback.set(Some(if ok { ("partyQuestCopied", false) } else { ("partyQuestCopyError", true) }));
            });
        })
    };
    let paste = {
        let received = received.clone();
        Callback::from(move |event: InputEvent| received.set(event.target_unchecked_into::<HtmlTextAreaElement>().value()))
    };
    let import = {
        let callback = props.action.clone();
        let received = received.clone();
        let feedback = feedback.clone();
        Callback::from(move |_| {
            let result = act(&callback, Action::ImportQuests { code: (*received).clone() }).ok().and_then(|value| value.as_string());
            let (key, warning) = match result.as_deref() {
                Some("ok") => {
                    received.set(String::new());
                    ("partyQuestImported", false)
                }
                Some("wrong_room") => ("partyQuestWrongRoom", true),
                Some("unknown_member") => ("partyQuestUnknownMember", true),
                Some("older") => ("partyQuestOlder", true),
                _ => ("partyQuestInvalid", true),
            };
            feedback.set(Some((key, warning)));
        })
    };
    let show = {
        let callback = props.action.clone();
        Callback::from(move |event: Event| emit(&callback, Action::ShowQuests { enabled: event.target_unchecked_into::<HtmlInputElement>().checked() }))
    };
    html! {
        <details class="party-quests">
            <summary>{ label(t, "partyQuestTitle") }</summary>
            <div class="party-quests-body">
                <label class="radar-chk">
                    <input type="checkbox" checked={quests.share_live} onchange={Callback::from({ let callback = props.action.clone(); move |event: Event| emit(&callback, Action::ShareLiveQuests { enabled: event.target_unchecked_into::<HtmlInputElement>().checked() }) })} />
                    { " " }{ label(t, "partyQuestShareLive") }
                </label>
                if !quests.recommendations.is_empty() {
                    <div class="party-note">{ label(t, "partyQuestRecommended") }</div>
                    {for quests.recommendations.iter().map(|recommendation| html! {
                        <button key={recommendation.id.clone()} type="button" class="link-btn" title={recommendation.quests.join(" · ")} onclick={Callback::from({ let callback = props.action.clone(); let id = recommendation.id.clone(); move |_| emit(&callback, Action::PickQuestMap { id: id.clone() }) })}>{ format!("{} · {}", recommendation.name, recommendation.shared) }</button>
                    })}
                }
                <p class="party-note">{ label(t, "partyQuestHint") }</p>
                <label class="radar-chk"><input type="checkbox" checked={quests.show} onchange={show} />{ " " }{ label(t, "partyQuestShow") }</label>
                <div class="party-row">
                    <button type="button" disabled={!quests.can_export} onclick={export}>{ label(t, "partyQuestExport") }</button>
                    if !exported.is_empty() {
                        <button type="button" onclick={copy}>{ label(t, "partyQuestCopy") }</button>
                    }
                </div>
                if connected && !quests.can_export {
                    <span class="party-note">{ label(t, "partyQuestNeedsMap") }</span>
                }
                if !exported.is_empty() {
                    <textarea rows="2" readonly={true} value={(*exported).clone()} aria-label={label(t, "partyQuestExport")} />
                }
                <textarea rows="2" value={(*received).clone()} oninput={paste} maxlength={crate::party_quests::MAX_CODE_BYTES.to_string()}
                    aria-label={label(t, "partyQuestPaste")} placeholder={label(t, "partyQuestPaste")} />
                <div class="party-row">
                    <button type="button" disabled={!connected || received.trim().is_empty()} onclick={import}>{ label(t, "partyQuestImport") }</button>
                    <span role="status" class={feedback.filter(|(_, warning)| *warning).map_or("party-note", |_| "party-warn")}>
                        { feedback.map(|(key, _)| label(t, key)) }
                    </span>
                </div>
                {for quests.shares.iter().map(|share| {
                    let mode = match share.mode.as_str() {
                        "pve" => "PvE",
                        "pvp-season" => "PvP Seasonal",
                        _ => "PvP",
                    };
                    html! {
                        <div class="party-row" key={share.id.clone()}>
                            <span class="party-quest-dot" style={format!("background: {}", badge_color(&share.color))} />
                            <span>{ format!("{} · {} · {} · {}", share.name, share.map, mode, share.count) }</span>
                            { button(props, Action::RemoveQuests { id: share.id.clone() }, "partyQuestRemove") }
                        </div>
                    }
                })}
            </div>
        </details>
    }
}

fn member_row(props: &Props<Room>, member: &Member, edit: &UseStateHandle<Option<Alias>>, now: f64) -> Html {
    let t = &props.data.t;
    let alias = if let Some(current) = edit.as_ref().filter(|alias| alias.mid == member.mid) {
        let write_alias = {
            let mid = member.mid.clone();
            let edit = edit.clone();
            Callback::from(move |event: InputEvent| edit.set(Some(Alias { mid: mid.clone(), value: event.target_unchecked_into::<HtmlInputElement>().value() })))
        };
        let finish = {
            let mid = member.mid.clone();
            let edit = edit.clone();
            let callback = props.action.clone();
            Callback::from(move |event: FocusEvent| {
                emit(&callback, Action::Alias { id: mid.clone(), value: event.target_unchecked_into::<HtmlInputElement>().value() });
                edit.set(None);
            })
        };
        let key = {
            let edit = edit.clone();
            Callback::from(move |event: KeyboardEvent| match event.key().as_str() {
                "Enter" => { let _ = event.target_unchecked_into::<HtmlInputElement>().blur(); }
                "Escape" => edit.set(None),
                _ => {}
            })
        };
        html! {
            <input type="text" class="party-alias" autofocus={true} value={current.value.clone()} maxlength="16"
                placeholder={member.orig.as_ref().unwrap_or(&member.name).clone()} oninput={write_alias} onblur={finish} onkeydown={key} aria-label={label(t, "partyAlias")} />
        }
    } else {
        let open = {
            let edit = edit.clone();
            let mid = member.mid.clone();
            let value = member.orig.as_ref().map(|_| member.name.clone()).unwrap_or_default();
            Callback::from(move |_| edit.set(Some(Alias { mid: mid.clone(), value: value.clone() })))
        };
        let original = member.orig.as_ref().map(|name| format!("{}: {name}", label(t, "partyAliasOrig")));
        html! {
            <>
                <span title={original}>{ &member.name }</span>
                <button type="button" class="party-alias-btn" title={label(t, "partyAliasHint")} aria-label={label(t, "partyAlias")} onclick={open}>{ "✎" }</button>
            </>
        }
    };
    html! {
        <div key={member.mid.clone()} class="party-mem">
            <span class="party-dot" style={format!("background: {}; opacity: {}", badge_color(&member.color), if member.online { 1.0 } else { 0.4 })} />{ " " }
            { alias }
            <span class="st">{ member_status(member, &props.data, now) }</span>
        </div>
    }
}
