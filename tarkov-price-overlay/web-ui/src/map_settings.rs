use gloo_net::http::Request;
use js_sys::Function;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};

fn preference(id: &str) -> Option<(&'static str, &'static str, &'static str, bool)> {
    match id {
        "mini_snap" => Some(("tarkov.radar.miniSnap", "1", "0", true)),
        "mini_auto_hide" => Some(("tarkov.radar.miniAutoHide", "1", "0", true)),
        "mini_with_wide" => Some(("tarkov.radar.miniWithWide", "1", "0", false)),
        "radar_enabled" => Some(("tarkov.radar.enabled", "true", "false", true)),
        _ => None,
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[wasm_bindgen]
pub fn load_map_preference(id: &str) -> bool {
    let Some((key, on, off, default)) = preference(id) else { return false };
    let value = storage().and_then(|storage| storage.get_item(key).ok().flatten());
    if default { value.as_deref() != Some(off) } else { value.as_deref() == Some(on) }
}

#[wasm_bindgen]
pub fn save_map_preference(id: &str, enabled: bool) -> bool {
    preference(id).is_some_and(|(key, on, off, _)| {
        storage().is_some_and(|storage| storage.set_item(key, if enabled { on } else { off }).is_ok())
    })
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
struct Folder {
    folder: Option<String>,
    source: String,
    prune_keep: Option<u32>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum FolderRequest {
    Load,
    Open,
    SetPath { path: String },
    SetPrune { keep: u32 },
}

#[derive(Serialize, Deserialize)]
struct Prune {
    prune_keep: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct ErrorDetail {
    detail: Option<String>,
}

#[wasm_bindgen]
pub async fn request_map_folder(engine: String, action: JsValue) -> Result<JsValue, JsValue> {
    let action: FolderRequest = serde_wasm_bindgen::from_value(action)?;
    let folder = format!("{engine}/radar/folder");
    let request = match &action {
        FolderRequest::Load => Request::get(&folder).build(),
        FolderRequest::Open => Request::post(&format!("{folder}/open")).build(),
        FolderRequest::SetPath { path } => {
            #[derive(Serialize)]
            struct Path<'a> { path: &'a str }
            Request::post(&folder).json(&Path { path })
        }
        FolderRequest::SetPrune { keep } => {
            #[derive(Serialize)]
            struct Keep { keep: u32 }
            Request::post(&format!("{engine}/radar/prune")).json(&Keep { keep: *keep })
        }
    }.map_err(|error| JsValue::from_str(&error.to_string()))?;
    let response = request.send().await.map_err(|error| JsValue::from_str(&error.to_string()))?;
    let serializer = serde_wasm_bindgen::Serializer::new().serialize_missing_as_null(true);
    if !response.ok() {
        let detail = response.json::<ErrorDetail>().await.unwrap_or(ErrorDetail { detail: None });
        return Err(detail.serialize(&serializer)?);
    }
    match action {
        FolderRequest::Load | FolderRequest::SetPath { .. } => {
            let data: Folder = response.json().await.map_err(|error| JsValue::from_str(&error.to_string()))?;
            Ok(data.serialize(&serializer)?)
        }
        FolderRequest::SetPrune { .. } => {
            let data: Prune = response.json().await.map_err(|error| JsValue::from_str(&error.to_string()))?;
            Ok(data.serialize(&serializer)?)
        }
        FolderRequest::Open => Ok(JsValue::NULL),
    }
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    t: Text,
    wide: bool,
    wide_side: String,
    mini_snap: bool,
    mini_auto_hide: bool,
    mini_with_wide: bool,
    radar_enabled: bool,
    folder: Option<Folder>,
    folder_message: String,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Checkbox {
    Wide,
    MiniSnap,
    MiniAutoHide,
    MiniWithWide,
    RadarEnabled,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Check { setting: Checkbox, enabled: bool },
    Side { value: String },
    PickFolder,
    OpenFolder,
    AutoFolder,
    Prune { keep: u32 },
}

fn click(action: &Function, event: Action) -> Callback<MouseEvent> {
    let action = action.clone();
    Callback::from(move |_| emit(&action, event.clone()))
}

fn checkbox(props: &Props<Settings>, id: &'static str, text: (&str, &str, &str), setting: Checkbox, checked: bool) -> Html {
    let (name, title, hint) = text;
    let t = &props.data.t;
    let action = props.action.clone();
    let onchange = Callback::from(move |event: Event| {
        emit(&action, Action::Check {
            setting,
            enabled: event.target_unchecked_into::<HtmlInputElement>().checked(),
        });
    });
    html! {
        <>
            <div class="settings-row" title={label(t, title)}>
                <label for={id}>{ label(t, name) }</label>
                <input type="checkbox" {id} {checked} {onchange} />
            </div>
            <div class="settings-sub">{ label(t, hint) }</div>
        </>
    }
}

#[function_component]
pub fn MapSettings(props: &Props<Settings>) -> Html {
    let d = &props.data;
    let t = &d.t;
    let prune_keep = d.folder.as_ref().and_then(|folder| folder.prune_keep)
        .filter(|keep| [20, 50, 100, 300].contains(keep)).unwrap_or(0);
    let prune_select = use_node_ref();
    {
        let prune_select = prune_select.clone();
        use_effect_with(prune_keep, move |keep| {
            if let Some(select) = prune_select.cast::<HtmlSelectElement>() {
                select.set_value(&keep.to_string());
            }
        });
    }
    let folder_hint = if !d.folder_message.is_empty() {
        d.folder_message.clone()
    } else if let Some(folder) = &d.folder {
        folder.folder.as_ref().map_or_else(|| label(t, "radarNoFolder"), |name| {
            let tag = if folder.source == "manual" { "radarFolderManualTag" } else { "radarFolderAutoTag" };
            format!("{} {name}", label(t, tag))
        })
    } else {
        String::new()
    };
    let side_changed = {
        let action = props.action.clone();
        Callback::from(move |event: Event| {
            emit(&action, Action::Side { value: event.target_unchecked_into::<HtmlSelectElement>().value() });
        })
    };
    let prune_changed = {
        let action = props.action.clone();
        Callback::from(move |event: Event| {
            let select = event.target_unchecked_into::<HtmlSelectElement>();
            if let Ok(keep) = select.value().parse() {
                select.set_value(&prune_keep.to_string());
                emit(&action, Action::Prune { keep });
            }
        })
    };
    html! {
        <>
            <div class="settings-section-header">{ label(t, "mapSection") }</div>
            { checkbox(props, "wide-mode", ("wideMode", "wideModeHint", "subWideMode"), Checkbox::Wide, d.wide) }
            <div class="settings-row" title={label(t, "wideMapSideHint")}>
                <label for="wide-map-side">{ label(t, "wideMapSide") }</label>
                <select id="wide-map-side" onchange={side_changed}>
                    { for [
                        ("left", "wideMapSideLeft"), ("right", "wideMapSideRight"), ("top", "wideMapSideTop"), ("bottom", "wideMapSideBottom"),
                    ].into_iter().map(|(side, name)| html! {
                        <option value={side} selected={d.wide_side == side}>{ label(t, name) }</option>
                    }) }
                </select>
            </div>
            <div class="settings-sub">{ label(t, "wideMapSideHint") }</div>
            { checkbox(props, "mini-snap", ("radarMiniSnap", "radarMiniSnapHint", "radarMiniSnapHint"), Checkbox::MiniSnap, d.mini_snap) }
            { checkbox(props, "mini-autohide", ("radarMiniAutoHide", "radarMiniAutoHideHint", "radarMiniAutoHideHint"), Checkbox::MiniAutoHide, d.mini_auto_hide) }
            { checkbox(props, "mini-with-wide", ("radarMiniWithWide", "radarMiniWithWideHint", "radarMiniWithWideHint"), Checkbox::MiniWithWide, d.mini_with_wide) }
            { checkbox(props, "radar-enabled", ("radarSettingLabel", "radarSettingHint", "subRadarSetting"), Checkbox::RadarEnabled, d.radar_enabled) }
            <div class="settings-row" title={label(t, "radarFolderHint")}>
                <label>{ label(t, "radarFolderLabel") }</label>
                <span style="display: flex; gap: 6px; flex-wrap: wrap; justify-content: flex-end">
                    <button type="button" class="reset-btn" onclick={click(&props.action, Action::PickFolder)}>{ label(t, "radarFolderPick") }</button>
                    if let Some(folder) = d.folder.as_ref().and_then(|folder| folder.folder.as_ref()).filter(|folder| !folder.is_empty()) {
                        <button type="button" class="reset-btn" title={folder.clone()} onclick={click(&props.action, Action::OpenFolder)}>{ label(t, "radarFolderOpen") }</button>
                    }
                    if d.folder.as_ref().is_some_and(|folder| folder.source == "manual") {
                        <button type="button" class="reset-btn" onclick={click(&props.action, Action::AutoFolder)}>{ label(t, "radarFolderAuto") }</button>
                    }
                </span>
            </div>
            <div class="settings-hint" style="word-break: break-all">{ folder_hint }</div>
            <div class="settings-row" title={label(t, "radarPruneHint")}>
                <label for="radar-prune">{ label(t, "radarPruneLabel") }</label>
                <select id="radar-prune" ref={prune_select} onchange={prune_changed}>
                    <option value="0" selected={prune_keep == 0}>{ label(t, "radarPruneOff") }</option>
                    { for [20, 50, 100, 300].into_iter().map(|keep| html! {
                        <option value={keep.to_string()} selected={prune_keep == keep}>
                            { label(t, "radarPruneKeep").replacen("{n}", &keep.to_string(), 1) }
                        </option>
                    }) }
                </select>
            </div>
            <div class="settings-hint">{ label(t, "radarPruneHint") }</div>
        </>
    }
}
