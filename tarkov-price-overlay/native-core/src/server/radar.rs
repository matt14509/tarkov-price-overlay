use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime};

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::Json;
use dact_native::ocr::edit_ratio;
use dact_native::quest_tracker::Mode;
use dact_native::screenshots::{self, Screenshot};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::documents::{language, loc, mode, rows};
use crate::maps::{self, array_point, event_base, map_by_slug, Point, MapData};
use crate::{blocking, App};

#[derive(Default)]
pub struct Radar {
    last_folder: Option<(PathBuf, SystemTime)>,
    latest: Option<Screenshot>,
    last_pruned: Option<(PathBuf, String)>,
    mode: Option<(PathBuf, Instant, Option<Mode>)>,
    exfil_seen: BTreeSet<PathBuf>,
    exfil_queue: VecDeque<Exfil>,
    exfil_busy: bool,
    exits: Option<(String, Option<i64>, BTreeSet<String>)>,
    game_alive: GameAlive,
    tasks: Option<RadarTasks>,
}

struct RadarTasks {
    mode: String,
    source: Weak<Value>,
    data: Arc<serde_json::Map<String, Value>>,
}

#[derive(Default)]
struct GameAlive {
    checked: Option<Instant>,
    seen: bool,
    absent: u8,
    closed_at: Option<i64>,
}

impl GameAlive {
    fn apply(&mut self, mut state: crate::raid_logs::RaidState, now: i64) -> crate::raid_logs::RaidState {
        if state.state != "raid" {
            return state;
        }
        if self.checked.is_none_or(|checked| checked.elapsed() >= Duration::from_secs(10)) {
            self.checked = Some(Instant::now());
            match game_running() {
                Some(true) => {
                    self.seen = true;
                    self.absent = 0;
                    self.closed_at = None;
                }
                Some(false) => {
                    self.absent = self.absent.saturating_add(1);
                    if self.absent >= 2 {
                        self.closed_at.get_or_insert(now);
                    }
                }
                None => {},
            }
        }
        if self.seen && self.closed_at.is_some() {
            state.state = "out";
            state.ts = self.closed_at;
        }
        state
    }
}

#[cfg(windows)]
fn game_running() -> Option<bool> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..unsafe { std::mem::zeroed() } };
    let result = if unsafe { Process32FirstW(handle, &mut entry) } == 0 {
        None
    } else {
        let mut found = false;
        loop {
            let end = entry.szExeFile.iter().position(|&ch| ch == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case("EscapeFromTarkov.exe") {
                found = true;
                break;
            }
            if unsafe { Process32NextW(handle, &mut entry) } == 0 {
                break;
            }
        }
        Some(found)
    };
    unsafe { CloseHandle(handle) };
    result
}

#[cfg(not(windows))]
fn game_running() -> Option<bool> {
    None
}

#[derive(Clone)]
struct Exfil {
    mode: &'static str,
    path: PathBuf,
    slug: String,
    raid: Option<i64>,
    lang: String,
    hinted: bool,
}

impl Radar {
    fn shot(&mut self, folder: Option<&Path>) -> Option<Screenshot> {
        let folder = folder?;
        let Ok(modified) = folder.metadata().and_then(|metadata| metadata.modified()) else {
            return None;
        };
        if self.last_folder.as_ref().is_none_or(|(path, at)| path != folder || *at != modified) {
            if let Ok(shot) = screenshots::latest(folder) {
                self.latest = shot;
                self.last_folder = Some((folder.to_owned(), modified));
            }
        }
        self.latest.clone()
    }

    pub fn live_mode(&mut self, folder: &Path) -> Option<Mode> {
        if let Some((path, at, mode)) = &self.mode {
            if path == folder && at.elapsed() < Duration::from_secs(10) {
                return *mode;
            }
        }
        let last = folder.read_dir().ok()?.flatten().filter_map(|entry| entry.metadata().ok()?.modified().ok()).max()?;
        let mode = if last.elapsed().ok().is_some_and(|age| age < Duration::from_secs(1800)) { dact_native::quest_tracker::mode_segments(folder, &mut BTreeSet::new()).and_then(|segments| segments.last().map(|(_, mode)| *mode)).filter(|mode| matches!(mode, Mode::Pvp | Mode::Pve | Mode::Season)) } else { None };
        self.mode = Some((folder.to_owned(), Instant::now(), mode));
        mode
    }

    fn my_exits(&self, slug: &str, raid: Option<i64>) -> Option<BTreeSet<String>> {
        self.exits.as_ref().filter(|(map, previous, _)| map == slug && (raid.is_none() || raid == *previous)).map(|(_, _, names)| names.clone())
    }
}

#[test]
fn customs_exit_numbers_survive_ocr_without_matching_other_bunkers() {
    let candidates = ["ZB-1011", "ZB-1013", "Smugglers' Bunker (ZB-1012)"].map(|s| (s.to_owned(), s.to_owned()));
    for line in ["ВЫХОДО2 3Б-1013", "ВЫХОД02 ЗБ 1013", "36-1013", "ZB1013"] {
        assert_eq!(match_exits(&[line.into()], &candidates), BTreeSet::from(["ZB-1013".into()]));
    }
    let lines = ["ВЫХОД02 3Б-1013", "ВЫХОДОЗ 36-1011", "ПЕРЕХОД01 ZB-1012", "ZB-1019"].map(String::from);
    assert_eq!(match_exits(&lines, &candidates), BTreeSet::from(["ZB-1011".into(), "ZB-1013".into()]));
}

fn normalized(value: &str) -> String {
    value.to_lowercase().replace('ё', "е").chars().map(|ch| if ch.is_alphanumeric() { ch } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn match_exits(lines: &[String], candidates: &[(String, String)]) -> BTreeSet<String> {
    static ZB: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(||
        regex::Regex::new(r"\b[zз3] *[bбв6] *([0-9oоil]{3,4})\b").unwrap());
    let mut normalized_names = Vec::new();
    let mut bare: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, english) in candidates {
        let value = normalized(name);
        if value.len() >= 2 {
            normalized_names.push((value, english.clone()));
        }
        if let Some((base, _)) = name.rsplit_once('(') {
            bare.entry(normalized(base)).or_default().insert(english.clone());
        }
    }
    normalized_names.extend(bare.into_iter().filter(|(_, names)| names.len() == 1).filter_map(|(base, names)| Some((base, names.into_iter().next()?))));
    let mut found = BTreeSet::new();
    for line in lines {
        let line = normalized(line);
        if line.starts_with("transit") || line.starts_with("переход") {
            continue;
        }
        // Match the bunker number exactly before fuzzy matching drops numeric words.
        if let Some(code) = ZB.captures(&line) {
            let number = code[1].replace(['о', 'o'], "0").replace(['i', 'l'], "1");
            let key = format!("zb{number}");
            if let Some((_, name)) = candidates.iter().find(|(_, en)| maps::norm(en).ends_with(&key)) {
                found.insert(name.clone());
            }
            continue;
        }
        let matches = normalized_names.iter().filter(|(name, _)| name.len() >= 4 && format!(" {line} ").contains(&format!(" {name} "))).max_by_key(|(name, _)| name.len());
        if let Some((_, name)) = matches {
            found.insert(name.clone());
            continue;
        }
        let words: Vec<_> = line.split_whitespace().filter(|word| !word.chars().all(|ch| ch.is_ascii_digit())).collect();
        let best = normalized_names.iter().filter_map(|(name, english)| {
            let count = name.split_whitespace().count();
            let score = words.windows(count.max(1)).map(|part| edit_ratio(&part.join(" "), name)).fold(0.0, f64::max);
            (score >= 0.8).then_some((score, english))
        }).max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, english)) = best {
            found.insert(english.clone());
        }
    }
    found
}

fn exfil_read(app: &App, request: &Exfil) -> Result<BTreeSet<String>, String> {
    let image = image::open(&request.path).map_err(|error| error.to_string())?.into_rgb8();
    if !request.hinted && !dact_native::ocr::has_exfil_banner(&image) {
        return Ok(BTreeSet::new());
    }
    let regions = app.lookup.read_exfil(&image, &app.assets)?;
    let mut items: Vec<_> = regions.into_iter().filter(|region| region.confidence > 0.2).map(|region| {
        let min_y = region.bounds.iter().map(|point| point[1]).min().unwrap_or_default();
        let max_y = region.bounds.iter().map(|point| point[1]).max().unwrap_or_default();
        let min_x = region.bounds.iter().map(|point| point[0]).min().unwrap_or_default();
        ((min_y + max_y) as f64 / 2.0, min_x, max_y - min_y, region.text)
    }).collect();
    let mut heights: Vec<_> = items.iter().map(|row| row.2).collect();
    heights.sort_unstable();
    let tol = heights.get(heights.len() / 2).copied().unwrap_or(16) as f64 * 0.5;
    items.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut lines: Vec<(f64, Vec<(u32, String)>)> = Vec::new();
    for (y, x, _, text) in items {
        if let Some((_, line)) = lines.last_mut().filter(|(at, _)| (y - *at).abs() <= tol) {
            line.push((x, text));
        } else {
            lines.push((y, vec![(x, text)]));
        }
    }
    let lines: Vec<_> = lines.into_iter().map(|(_, mut line)| { line.sort_by_key(|row| row.0); line.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join(" ") }).collect();
    let data = MapData::for_mode(&app.documents, &request.lang, request.mode);
    let candidates: Vec<_> = maps::exits(&data, &request.slug, request.mode, [0.0; 3], None).iter().filter(|row| row["kind"] == "extract").flat_map(|row| {
        let english = row["en"].as_str().unwrap_or_default();
        let local = row["name"].as_str().unwrap_or(english);
        [(english.to_owned(), english.to_owned()), (local.to_owned(), english.to_owned())]
    }).collect();
    Ok(match_exits(&lines, &candidates))
}

fn queue_exfil(app: &App, request: Exfil) {
    let mut radar = app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if radar.exfil_seen.contains(&request.path) || radar.exfil_queue.len() >= 20 {
        return;
    }
    radar.exfil_seen.insert(request.path.clone());
    radar.exfil_queue.push_back(request);
    if radar.exfil_busy {
        return;
    }
    radar.exfil_busy = true;
    let app = app.clone();
    std::thread::spawn(move || loop {
        let request = {
            let mut radar = app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match radar.exfil_queue.pop_back() {
                Some(request) => request,
                None => {
                    radar.exfil_busy = false;
                    return;
                }
            }
        };
        match exfil_read(&app, &request) {
            Ok(names) if names.len() >= 2 => {
                let mut radar = app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                match &mut radar.exits {
                    Some((slug, raid, previous)) if slug == &request.slug && *raid == request.raid => previous.extend(names),
                    _ => radar.exits = Some((request.slug, request.raid, names)),
                }
            }
            Err(error) => {
                eprintln!("[radar] exfil OCR: {error}");
                app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner).exfil_seen.remove(&request.path);
            }
            _ => {},
        }
    });
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct RadarQuery {
    lang: String,
    game_mode: String,
    map: Option<String>,
    full: bool,
    light: bool,
    story: Option<String>,
    glang: Option<String>,
    oat: Option<f64>,
}

fn story_targets(app: &App, chapter: &str, slug: &str, folders: &[PathBuf], local: &Value, lang: &str, player: (Point, Option<f64>)) -> (Vec<Value>, Vec<String>) {
    let (automatic, stale) = if chapter == "auto" { app.story.lock().unwrap_or_else(std::sync::PoisonError::into_inner).automatic(folders) } else { (BTreeMap::new(), BTreeSet::new()) };
    let mut output: BTreeMap<(String, i64, i64), Value> = BTreeMap::new();
    for mark in rows(&crate::story::DOCUMENT["marks"]) {
        let Some(chapter_id) = mark["chapter"].as_str() else {
            continue;
        };
        if chapter == "auto" && !automatic.get(chapter_id).is_some_and(|quests| quests.iter().any(|id| mark["quest"] == *id)) || chapter != "auto" && chapter != "all" && chapter != chapter_id {
            continue;
        }
        let info = rows(&crate::story::DOCUMENT["chapters"]).find(|row| row["id"] == chapter_id).unwrap_or(&Value::Null);
        let name_key = format!("{} name", info["questId"].as_str().unwrap_or_default());
        let name = local[&name_key].as_str().or_else(|| maps::STORY_LOC[lang][&name_key].as_str()).or_else(|| info["name"].as_str()).unwrap_or(chapter_id);
        let desc = mark["id"].as_str().and_then(|id| local[id].as_str().or_else(|| maps::STORY_LOC[lang][id].as_str())).or_else(|| mark["en"].as_str()).unwrap_or_default();
        for point in rows(&mark["points"]).filter(|point| point["map"] == maps::base(slug)) {
            let points: Vec<_> = rows(&point["pts"]).filter_map(|point| Some((point[0].as_f64()?, point[1].as_f64()?))).collect();
            if points.is_empty() {
                continue;
            }
            let x = points.iter().map(|point| point.0).sum::<f64>() / points.len() as f64;
            let z = points.iter().map(|point| point.1).sum::<f64>() / points.len() as f64;
            let key = (chapter_id.to_owned(), x.round() as i64, z.round() as i64);
            if let Some(row) = output.get_mut(&key) {
                let previous = row["objective"].as_str().unwrap_or_default();
                if !desc.is_empty() && !previous.contains(desc) {
                    row["objective"] = json!(format!("{previous} / {desc}"));
                }
            } else {
                let mut row = maps::target("quest", name, [x, player.0[1], z], player.0, player.1);
                row["objective"] = json!(desc);
                row["optional"] = json!(false);
                row["task"] = mark["id"].clone();
                row["story"] = json!(chapter_id);
                row["stale"] = json!(chapter == "auto" && stale.contains(chapter_id));
                output.insert(key, row);
            }
        }
    }
    (output.into_values().collect(), automatic.into_keys().collect())
}

fn state(app: &App, query: RadarQuery) -> Value {
    let lang = language(if query.lang.is_empty() { "ru" } else { &query.lang });
    let settings = app.radar_settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let info = settings.folder_info();
    let folder = info["folder"].as_str().map(PathBuf::from);
    let mut shot = {
        let mut radar = app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let shot = radar.shot(folder.as_deref());
        if let Some((folder, shot)) = folder.as_ref().zip(shot.as_ref()) {
            let key = (folder.clone(), shot.name.clone());
            if settings.prune_keep.is_some() && radar.last_pruned.as_ref() != Some(&key) {
                radar.last_pruned = Some(key);
                settings.prune(folder);
            }
        }
        shot
    };
    let now = chrono::Utc::now().timestamp();
    let shot_value = |shot: &Screenshot| json!({"id": shot.name, "ts": shot.ts, "age": maps::round(now as f64 - shot.ts), "x": shot.pose.x, "y": shot.pose.y, "z": shot.pose.z, "heading": shot.pose.heading()});
    let mut result = json!({"folder": info["folder"], "folder_source": info["source"], "shot": shot.as_ref().map(shot_value), "map": null, "map_source": null, "preset": null, "targets": [], "maps": [], "auto_shot": app.auto_shot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).status()});
    let install = app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner).effective_install();
    let folders = install.as_deref().map(dact_native::game_paths::list_log_folders).unwrap_or_default();
    let (timeline, latest) = {
        let mut logs = app.raid_logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        (logs.timeline(&folders[folders.len().saturating_sub(3)..], true), logs.timeline(&folders[folders.len().saturating_sub(1)..], true))
    };
    if !folders.is_empty() {
        let state = app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner).game_alive.apply(latest.state(), now);
        if let Some(clock) = app.raid_logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clock(folders.last().map(PathBuf::as_path), &state, now) {
            result["raid_clock"] = clock;
        }
        result["raid"] = json!(state);
    }
    let load = timeline.loading_after(shot.as_ref().map(|shot| shot.ts), now);
    if let Some(load) = load {
        result["loading"] = json!({"map": load.map.map(event_base), "ts": load.ts});
    }
    let mut slug = query.map.as_deref().filter(|map| !map.is_empty()).map(event_base);
    let mut source = slug.map(|_| "manual");
    let mut raid = None;
    let pre_raid = slug.is_none() && load.is_some();
    if pre_raid {
        let load = load.unwrap();
        slug = load.map.map(event_base);
        raid = Some(load.ts);
        source = Some("log");
        result["pre_raid"] = json!(true);
        result["preset"] = json!(load.preset);
        result["shot"] = Value::Null;
        shot = None;
    } else if slug.is_none() {
        if let Some(load) = shot.as_ref().and_then(|shot| timeline.map_at(shot.ts, &BTreeMap::new())) {
            slug = load.map.map(event_base);
            raid = Some(load.ts);
            source = Some("log");
            result["preset"] = json!(load.preset);
        }
    }
    if let Some(raid) = raid {
        result["raid_ts"] = json!(raid);
        if let Some(started) = latest.raid_started_at(Some(raid)) {
            result["raid_started_ts"] = json!(started);
        }
    }
    if let Some(side) = timeline.side_at(shot.as_ref().map_or(now, |shot| shot.ts as i64), raid) {
        result["raid_side"] = json!(side);
    }
    let log_mode = folders.last().and_then(|folder| app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner).live_mode(folder));
    let game_mode = log_mode.map(|mode| match mode { Mode::Pve => "pve", Mode::Season => "pvp-season", _ => "regular" }).unwrap_or_else(|| mode(&query.game_mode));
    if let Some((folder, shot, slug)) = folder.as_ref().zip(shot.as_ref()).zip(slug).map(|((folder, shot), slug)| (folder, shot, slug)) {
        let hinted = query.oat.is_some_and(|oat| (-1.0..=15.0).contains(&(shot.ts - oat)))
            || app.auto_shot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).exit_shot(shot.ts);
        queue_exfil(app, Exfil { mode: game_mode, path: folder.join(&shot.name), slug: slug.to_owned(), raid, lang: language(query.glang.as_deref().unwrap_or(lang)).to_owned(), hinted });
        if let Some(exits) = app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner).my_exits(slug, raid) {
            result["my_exits"] = json!(exits);
            if result["raid_side"].is_null() {
                let mut pmc = 0;
                let mut scav = 0;
                for name in exits {
                    match maps::extract_faction(slug, &name).1 {
                        Some("pmc") => pmc += 1,
                        Some("scav") => scav += 1,
                        _ => {},
                    }
                }
                if pmc >= 2 && pmc >= 3 * scav || scav >= 2 && scav >= 3 * pmc {
                    result["raid_side"] = json!(if pmc > scav { "pmc" } else { "scav" });
                    result["raid_side_source"] = json!("exits");
                }
            }
        }
    }
    result["setting_mode"] = json!(mode(&query.game_mode));
    result["quest_mode"] = json!(game_mode);
    result["quest_mode_source"] = json!(if log_mode.is_some() { "log" } else { "setting" });
    if !query.full && (query.light || (query.map.is_none() && !shot.as_ref().is_some_and(|shot| now as f64 - shot.ts < 900.0))) {
        if let Some(slug) = slug {
            result["map"] = json!({"id": slug});
            result["map_source"] = json!(source);
        }
        result["light"] = json!(true);
        return result;
    }
    let data = MapData::for_mode(&app.documents, lang, game_mode);
    result["maps"] = json!(data.list());
    let task_loc = app.documents.task_locale(game_mode, lang);
    let mut chapters: Vec<_> = rows(&crate::story::DOCUMENT["chapters"]).collect();
    chapters.sort_by_key(|chapter| chapter["order"].as_u64().unwrap_or_default());
    result["story_chapters"] = json!(chapters.into_iter().map(|chapter| { let key = format!("{} name", chapter["questId"].as_str().unwrap_or_default()); json!({"id": chapter["id"], "name": task_loc[&key].as_str().or_else(|| maps::STORY_LOC[lang][&key].as_str()).or_else(|| chapter["name"].as_str())}) }).collect::<Vec<_>>());
    let Some(slug) = slug else {
        return result;
    };
    let rot = crate::map_image::meta(slug).and_then(|meta| meta["rot"].as_f64()).unwrap_or_default();
    result["map"] = json!({"id": slug, "name": map_by_slug(data.maps(), slug).map(|(_, map)| data.map_name(map)).unwrap_or(slug), "rot": rot});
    result["map_source"] = json!(source);
    let (origin, heading) = shot.as_ref().map(|shot| ([shot.pose.x, shot.pose.y, shot.pose.z], shot.pose.heading())).unwrap_or(([0.0; 3], None));
    let active_mode = Mode::request(game_mode);
    let tasks_doc = app.documents.mode(game_mode, "tasks");
    let statuses = crate::quests::statuses(app, active_mode);
    let manual = app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).manual(active_mode);
    let resolved: BTreeSet<_> = manual.iter().filter(|id| statuses.get(*id).is_some_and(|status| matches!(status.as_str(), "completed" | "failed"))).cloned().collect();
    let live: BTreeSet<_> = manual.difference(&resolved).cloned().collect();
    let active: BTreeSet<String> = statuses.iter().filter(|(_, status)| *status == "started").map(|(id, _)| id.clone()).chain(live.iter().cloned()).collect();
    if !resolved.is_empty() {
        result["manual_resolved"] = json!({active_mode.key(): resolved});
    }
    if !live.is_empty() {
        result["manual_started"] = json!(live);
    }
    result["active_quests"] = json!(active.len());
    let source = Arc::downgrade(&tasks_doc);
    let cached = app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner).tasks.as_ref()
        .filter(|tasks| tasks.mode == game_mode && tasks.source.ptr_eq(&source)).map(|tasks| tasks.data.clone());
    let tasks = cached.unwrap_or_else(|| {
        let data = Arc::new(maps::tasks(&tasks_doc, game_mode));
        app.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner).tasks = Some(RadarTasks {
            mode: game_mode.to_owned(), source, data: data.clone(),
        });
        data
    });
    if tasks_doc["tasks"].is_object() {
        result["quest_keys"] = json!(maps::quest_key_ids(&tasks, &active));
    }
    let mut targets = maps::exits(&data, slug, game_mode, origin, heading);
    let mut text_quests = crate::repeatable::radar(app, active_mode, &statuses, slug);
    if !active.is_empty() {
        let names = maps::key_names(&app.documents, game_mode, lang, &tasks);
        let english = app.documents.mode(game_mode, "tasks_en");
        let quest_targets = maps::QuestTargets { tasks: &tasks, locale: (&task_loc, &english), active: &active, key_names: &names };
        let positioned = maps::quest_targets(&data, slug, quest_targets, (origin, heading));
        let quest_targets = maps::QuestTargets { tasks: &tasks, locale: (&task_loc, &english), active: &active, key_names: &names };
        text_quests.extend(maps::unpositioned_quests(&data, slug, &quest_targets, &positioned));
        targets.extend(positioned);
    } else {
        let tracker = app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let other: BTreeMap<_, _> = [Mode::Pvp, Mode::Pve, Mode::Season].into_iter().filter(|mode| *mode != active_mode).map(|mode| (mode.key(), crate::quests::resolved(&tracker, mode, &app.documents).values().filter(|status| *status == "started").count())).filter(|(_, count)| *count != 0).collect();
        result["active_quests_other"] = json!(other);
    }
    if let Some(chapter) = query.story.as_deref().filter(|chapter| !chapter.is_empty()) {
        let (story, automatic) = story_targets(app, chapter, slug, &folders, &task_loc, lang, (origin, heading));
        targets.extend(story);
        result["story_site_hidden"] = json!(0);
        if chapter == "auto" {
            result["story_auto"] = json!(automatic);
        }
    }
    if shot.is_none() {
        for target in &mut targets {
            for key in ["dist", "rel", "dy"] {
                target[key] = Value::Null;
            }
        }
        targets.sort_by(|a, b| (a["kind"] != "quest").cmp(&(b["kind"] != "quest")).then(a["name"].as_str().cmp(&b["name"].as_str())));
    } else {
        targets.sort_by(|a, b| a["dist"].as_f64().unwrap_or_default().total_cmp(&b["dist"].as_f64().unwrap_or_default()));
    }
    result["targets"] = json!(targets);
    result["text_quests"] = json!(text_quests);
    result
}

pub async fn get(State(app): State<App>, headers: HeaderMap, Query(query): Query<RadarQuery>) -> Json<Value> {
    blocking(move || {
        let mut result = state(&app, query);
        if let Some(counts) = app.take_site_counts(&headers) {
            result["site"] = counts;
        }
        result
    }).await
}

#[derive(Deserialize)]
pub struct KeysQuery {
    item_id: String,
    #[serde(default)]
    map: Option<String>,
    #[serde(default = "super::default_lang")]
    lang: String,
    #[serde(default = "super::default_mode")]
    game_mode: String,
}

pub async fn locks(State(app): State<App>, Query(query): Query<KeysQuery>) -> Json<Value> {
    blocking(move || {
        let radar = state(&app, RadarQuery { lang: query.lang.clone(), game_mode: query.game_mode.clone(), ..RadarQuery::default() });
        let mut locks = Vec::new();
        if let Some(slug) = radar["map"]["id"].as_str() {
            if let Some(features) = app.map_features.get(&app.documents, slug, language(&query.lang), &query.game_mode) {
                for lock in rows(&features["locks"]).filter(|lock| lock["key"] == query.item_id) {
                    let mut row = json!({"p": lock["p"], "type": lock["type"], "dist": null, "rel": null, "dy": null});
                    if let Some((origin, target)) = maps::point(&radar["shot"]).zip(array_point(&lock["p"])) {
                        let (dist, rel, dy) = maps::relative(origin, target, radar["shot"]["heading"].as_f64());
                        row["dist"] = json!(dist);
                        row["rel"] = json!(rel);
                        row["dy"] = json!(dy);
                    }
                    locks.push(row);
                }
            }
        }
        locks.sort_by(|a, b| a["dist"].as_f64().unwrap_or(f64::MAX).total_cmp(&b["dist"].as_f64().unwrap_or(f64::MAX)));
        json!({"map": radar["map"], "locks": locks})
    }).await
}

fn is_key(item: &Value) -> bool {
    rows(&item["types"]).any(|kind| kind == "keys") || item["types"].as_str().is_some_and(|kind| kind == "keys")
}

fn key_spawn_points(data: &MapData, items: &Value, item_id: &str) -> (BTreeMap<String, Vec<Point>>, bool) {
    let mut found = BTreeMap::<String, Vec<Point>>::new();
    let mut mixed = BTreeMap::<String, Vec<Point>>::new();
    let mut seen = BTreeSet::new();
    for map in rows(data.maps()) {
        let Some(slug) = map["normalizedName"].as_str() else { continue };
        let slug = maps::base(maps::event_base(slug));
        if !maps::display_map(slug) { continue; }
        for slot in rows(&map["lootLoose"]) {
            let ids: BTreeSet<_> = rows(&slot["items"]).filter_map(|item| crate::documents::id(item).or_else(|| crate::documents::id(&item["item"])) ).collect();
            if !ids.contains(item_id) {
                continue;
            }
            let Some(point) = maps::point(&slot["position"]) else { continue };
            let point = point.map(|value| (value * 100.0).round() / 100.0);
            if seen.insert((slug, point.map(|value| (value * 2.0).round_ties_even() as i64))) {
                let matches = if ids.iter().filter(|&&id| is_key(&items[id])).count() >= 20 { &mut mixed } else { &mut found };
                matches.entry(slug.to_owned()).or_default().push(point);
            }
        }
    }
    if found.is_empty() { (mixed, true) } else { (found, false) }
}

fn key_spawn_row(slug: &str, point: Point, shot: &Value) -> Value {
    let floor = (slug == "streets-of-tarkov" && (point[0] + 40.8).hypot(point[2] - 42.0) <= 3.0 && (3.5..=8.0).contains(&point[1])).then_some("Second_Floor");
    let (dist, rel, dy) = maps::point(shot).map(|origin| {
        let (dist, rel, dy) = maps::relative(origin, point, shot["heading"].as_f64());
        (Some(dist), rel, Some(dy))
    }).unwrap_or_default();
    json!({"p": point, "floor": floor, "dist": dist, "rel": rel, "dy": dy})
}

pub async fn key_spawns(State(app): State<App>, Query(query): Query<KeysQuery>) -> Json<Value> {
    blocking(move || {
        let mut response = json!({"item_id": query.item_id, "map": null, "spawns": [], "others": [], "total": 0, "reason": null, "short": null});
        if query.item_id.is_empty() { response["reason"] = json!("no_item"); return response; }
        let items = app.documents.get("regular/items");
        if !items["items"].is_object() { response["reason"] = json!("no_data"); return response; }
        let items = &items["items"];
        if !is_key(&items[&query.item_id]) { response["reason"] = json!("not_key"); return response; }
        let english = app.documents.get("regular/items_en");
        response["short"] = json!(loc(&english, &english, &items[&query.item_id]["shortName"]));
        let data = MapData::for_mode(&app.documents, language(&query.lang), &query.game_mode);
        let (points, mixed) = key_spawn_points(&data, items, &query.item_id);
        response["total"] = json!(points.values().map(Vec::len).sum::<usize>());
        if points.is_empty() { response["reason"] = json!("no_coords"); return response; }
        response["mixed"] = json!(mixed);
        let radar = if query.map.is_none() { state(&app, RadarQuery { lang: query.lang.clone(), game_mode: query.game_mode.clone(), ..RadarQuery::default() }) } else { Value::Null };
        let map = query.map.as_deref().filter(|slug| !slug.is_empty()).or_else(|| radar["map"]["id"].as_str());
        let map_name = |slug: &str| {
            map_by_slug(data.maps(), slug).map(|(_, map)| data.map_name(map).to_owned()).unwrap_or_else(|| slug.to_owned())
        };
        let current = map.map(|slug| maps::base(maps::event_base(slug)));
        if let (Some(slug), Some(current)) = (map, current) {
            response["map"] = json!({"id": slug, "name": map_name(slug)});
            let mut spawns: Vec<_> = points.get(current).into_iter().flatten().map(|&point| key_spawn_row(current, point, &radar["shot"])).collect();
            spawns.sort_by(|a, b| a["dist"].as_f64().unwrap_or(f64::MAX).total_cmp(&b["dist"].as_f64().unwrap_or(f64::MAX)));
            response["spawns"] = json!(spawns);
        }
        let mut others: Vec<_> = points.iter().filter(|(slug, _)| Some(slug.as_str()) != current).map(|(slug, points)| json!({"id": slug, "name": map_name(slug), "n": points.len()})).collect();
        others.sort_by_key(|map| std::cmp::Reverse(map["n"].as_u64().unwrap_or(0)));
        response["others"] = json!(others);
        response
    }).await
}

fn active_party_quests(app: &App, game_mode: &str) -> BTreeSet<String> {
    let active_mode = Mode::request(game_mode);
    let _catalog = app.documents.mode(game_mode, "tasks");
    let status = crate::quests::statuses(app, active_mode);
    let manual = app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).manual(active_mode);
    status.iter().filter(|(_, status)| *status == "started").map(|(id, _)| id.clone())
        .chain(manual.into_iter().filter(|id| !status.get(id).is_some_and(|status| matches!(status.as_str(), "completed" | "failed"))))
        .filter(|id| id.len() == 24 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .collect()
}

fn party_map_tasks(app: &App, game_mode: &str, lang: &str, active: &BTreeSet<String>) -> BTreeMap<String, (String, BTreeMap<String, String>)> {
    let data = MapData::for_mode(&app.documents, lang, game_mode);
    let tasks = maps::tasks(&app.documents.mode(game_mode, "tasks"), game_mode);
    let local = app.documents.task_locale(game_mode, lang);
    let english = app.documents.task_locale(game_mode, "en");
    let mut result = BTreeMap::new();
    for map in rows(data.maps()) {
        let Some(slug) = map["normalizedName"].as_str().filter(|slug| maps::display_map(slug) && maps::base(slug) == *slug) else { continue };
        let targets = maps::quest_targets(&data, slug, maps::QuestTargets { tasks: &tasks, locale: (&local, &english), active, key_names: &BTreeMap::new() }, ([0.0; 3], None));
        let names: BTreeMap<_, _> = targets.iter().filter_map(|target| Some((target["task"].as_str()?.to_owned(), target["name"].as_str()?.to_owned()))).collect();
        if !names.is_empty() { result.insert(slug.to_owned(), (data.map_name(map).to_owned(), names)); }
    }
    result
}

#[derive(Deserialize)]
pub struct PartyMineQuery {
    #[serde(default = "super::default_mode")]
    game_mode: String,
}

pub async fn party_mine(State(app): State<App>, Query(query): Query<PartyMineQuery>) -> Json<Value> {
    blocking(move || {
        let game_mode = mode(&query.game_mode);
        let active = active_party_quests(&app, game_mode);
        let tasks = party_map_tasks(&app, game_mode, "en", &active);
        let ids: BTreeSet<_> = tasks.values().flat_map(|(_, tasks)| tasks.keys()).collect();
        json!({"m": if game_mode == "pve" { "pve" } else { "regular" }, "s": ids.into_iter().take(60).collect::<Vec<_>>()})
    }).await
}

#[derive(Deserialize)]
pub struct PartyMemberQuests {
    mid: String,
    #[serde(default)]
    s: Vec<String>,
}

#[derive(Deserialize)]
pub struct PartyQuestsQuery {
    #[serde(default = "super::default_mode")]
    game_mode: String,
    #[serde(default = "super::default_lang")]
    lang: String,
    #[serde(default)]
    members: Vec<PartyMemberQuests>,
}

pub async fn party_recommend(State(app): State<App>, Json(query): Json<PartyQuestsQuery>) -> Json<Value> {
    blocking(move || {
        let game_mode = mode(&query.game_mode);
        let mut members = BTreeMap::from([("me".to_owned(), active_party_quests(&app, game_mode))]);
        for member in query.members.into_iter().take(5) {
            if member.mid != "me" && !member.mid.is_empty() && member.mid.len() <= 40 {
                members.insert(member.mid, member.s.into_iter().filter(|id| id.len() == 24 && id.bytes().all(|byte| byte.is_ascii_hexdigit())).take(60).collect());
            }
        }
        let mut holders: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for (member, ids) in &members {
            for id in ids { holders.entry(id.clone()).or_default().insert(member); }
        }
        let shared: BTreeSet<_> = holders.iter().filter(|(_, members)| members.len() >= 2).map(|(id, _)| id.clone()).collect();
        let mut scores = Vec::new();
        for (slug, (name, tasks)) in party_map_tasks(&app, game_mode, language(&query.lang), &shared) {
            let mut people = BTreeSet::new();
            let mut full = 0;
            let mut weight = 0;
            let mut names = Vec::new();
            for (id, task) in tasks {
                let Some(who) = holders.get(&id) else { continue };
                weight += who.len();
                full += usize::from(who.len() == members.len());
                people.extend(who.iter().copied());
                names.push((who.len(), task));
            }
            names.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            scores.push((weight, full, names.len(), json!({"id": slug, "name": name, "shared": names.len(), "full": full, "people": people.len(), "quests": names.into_iter().take(3).map(|(_, name)| name).collect::<Vec<_>>() } )));
        }
        scores.sort_by(|a, b| (b.0, b.1, b.2).cmp(&(a.0, a.1, a.2)));
        json!({"maps": scores.into_iter().take(3).map(|(_, _, _, value)| value).collect::<Vec<_>>(), "members": members.len()})
    }).await
}

#[derive(Deserialize)]
pub struct CandidatesQuery {
    #[serde(default)]
    map: String,
    #[serde(default = "super::default_lang")]
    lang: String,
    #[serde(default = "super::default_mode")]
    game_mode: String,
}

pub async fn candidates(State(app): State<App>, Query(query): Query<CandidatesQuery>) -> Json<Value> {
    blocking(move || {
        let mode = mode(&query.game_mode);
        let lang = language(&query.lang);
        let manual = app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).manual(Mode::request(mode));
        let data = MapData::load(&app.documents, lang);
        let tasks = maps::tasks(&app.documents.mode(mode, "tasks"), mode);
        let status = crate::quests::statuses(&app, Mode::request(mode));
        let active: BTreeSet<String> = tasks.keys().filter(|id| !status.get(*id).is_some_and(|value| matches!(value.as_str(), "completed" | "failed"))).cloned().collect();
        if query.map.is_empty() {
            let locale = app.documents.task_locale(mode, lang);
            let english = app.documents.task_locale(mode, "en");
            let mut quests: Vec<_> = tasks.iter().filter(|(id, _)| active.contains(*id)).map(|(id, task)| {
                let label = format!("{id} name");
                let name = locale[&label].as_str().or_else(|| english[&label].as_str()).or_else(|| task["name"].as_str()).unwrap_or(id);
                json!({"id": id, "name": name, "started": status.get(id).is_some_and(|value| value == "started"), "manual": manual.contains(id)})
            }).collect();
            quests.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
            return json!({"quests": quests});
        }
        let targets = maps::quest_targets(&data, event_base(&query.map), maps::QuestTargets { tasks: &tasks, locale: (&app.documents.task_locale(mode, lang), &app.documents.mode(mode, "tasks_en")), active: &active, key_names: &BTreeMap::new() }, ([0.0; 3], None));
        let mut quests: Vec<_> = targets.into_iter().filter_map(|row| { let id = row["task"].as_str()?; Some((id.to_owned(), json!({"id": id, "name": row["name"], "started": status.get(id).is_some_and(|value| value == "started"), "manual": manual.contains(id)}))) }).collect::<BTreeMap<_, _>>().into_values().collect();
        quests.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        json!({"quests": quests})
    }).await
}
