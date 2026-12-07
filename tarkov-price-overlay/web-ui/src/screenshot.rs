use gloo_net::http::Request;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use web_sys::HtmlSelectElement;
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};
use crate::shot_state::{shot_view, Status, View, DEFAULT_AUTO_KEY, DEFAULT_GAME_KEY};

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Load,
    Toggle,
    SetKeys { key: String, manual_key: Option<String> },
}

#[wasm_bindgen]
pub async fn request_auto_shot(engine: String, action: JsValue, signal: Option<web_sys::AbortSignal>) -> Result<JsValue, JsValue> {
    let action: Action = serde_wasm_bindgen::from_value(action)?;
    let url = format!("{engine}/radar/auto_shot");
    let request = match action {
        Action::Load => Request::get(&url).abort_signal(signal.as_ref()).build(),
        Action::Toggle => Request::post(&url).header("Content-Type", "application/json").body("{}"),
        Action::SetKeys { key, manual_key } => {
            #[derive(Serialize)]
            struct Keys { key: String, manual_key: Option<String> }
            Request::put(&format!("{url}/keys")).json(&Keys { key, manual_key })
        }
    }.map_err(|error| JsValue::from_str(&error.to_string()))?;
    let response = request.send().await.map_err(|error| JsValue::from_str(&error.to_string()))?;
    if !response.ok() {
        return Err(JsValue::from_str(&format!("Screenshot settings: HTTP {}", response.status())));
    }
    let status: Status = response.json().await.map_err(|error| JsValue::from_str(&error.to_string()))?;
    status.serialize(&serde_wasm_bindgen::Serializer::new().serialize_missing_as_null(true)).map_err(Into::into)
}

pub fn shot_button(view: &View, click: Callback<MouseEvent>, tool: Option<&'static str>) -> Html {
    let stop_double_click = (tool == Some("auto-shot-compact"))
        .then(|| Callback::from(|event: MouseEvent| event.stop_propagation()));
    html! {
        <button type="button" class={classes!("radar-autoshot", view.state)}
            aria-pressed={(view.state != "off").to_string()} onclick={click} ondblclick={stop_double_click}
            title={view.title.clone()} data-tool={tool}>
            <span class="radar-shot-dot" aria-hidden="true" />{ &view.label }
        </button>
    }
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Button {
    t: Text,
    status: Option<Status>,
}

#[function_component]
pub fn AutoShotButton(props: &Props<Button>) -> Html {
    let action = props.action.clone();
    let click = Callback::from(move |_| emit(&action, Action::Toggle));
    shot_button(&shot_view(props.data.status.as_ref(), &props.data.t), click, Some("auto-shot"))
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Settings {
    t: Text,
    status: Option<Status>,
    saving: bool,
    failed: bool,
}

fn shortcut_options(selected: &str, unavailable: &str) -> Html {
    let keys = [DEFAULT_AUTO_KEY, DEFAULT_GAME_KEY].into_iter().map(str::to_owned)
        .chain((1..=12).map(|i| format!("F{i}")))
        .chain(["Insert", "Delete", "Home", "End", "PageUp", "PageDown", "Space", "ScrollLock"].into_iter().map(str::to_owned))
        .chain(('A'..='Z').chain('0'..='9').map(|key| key.to_string()));
    html! {
        {for keys.map(|key| html! {
            <option key={key.clone()} selected={key == selected} disabled={key == unavailable} value={key.clone()}>{ key }</option>
        })}
    }
}

#[function_component]
pub fn ScreenshotSettings(props: &Props<Settings>) -> Html {
    let settings = &props.data;
    let t = &settings.t;
    let status = settings.status.as_ref();
    let view = shot_view(status, t);
    let auto_key = status.and_then(|status| status.key.as_deref()).unwrap_or(DEFAULT_AUTO_KEY);
    let game_key = status.and_then(|status| status.game_key.as_deref()).unwrap_or(DEFAULT_GAME_KEY);
    let configured_manual_key = status.and_then(|status| status.manual_key.as_ref());
    let manual_key = configured_manual_key.and_then(|key| key.as_deref());
    let disabled = settings.saving || configured_manual_key.is_none();
    let auto_select = use_node_ref();
    let manual_select = use_node_ref();
    {
        let auto_select = auto_select.clone();
        let manual_select = manual_select.clone();
        use_effect_with(
            (auto_key.to_owned(), manual_key.unwrap_or("").to_owned(), settings.saving),
            move |(auto, manual, _)| {
                if let Some(select) = auto_select.cast::<HtmlSelectElement>() {
                    select.set_value(auto);
                }
                if let Some(select) = manual_select.cast::<HtmlSelectElement>() {
                    select.set_value(manual);
                }
            },
        );
    }
    let toggle = {
        let action = props.action.clone();
        Callback::from(move |_| emit(&action, Action::Toggle))
    };
    let change_auto = {
        let action = props.action.clone();
        let manual_key = manual_key.map(str::to_owned);
        Callback::from(move |event: Event| {
            let key = event.target_unchecked_into::<HtmlSelectElement>().value();
            emit(&action, Action::SetKeys { key, manual_key: manual_key.clone() });
        })
    };
    let change_manual = {
        let action = props.action.clone();
        let key = auto_key.to_owned();
        Callback::from(move |event: Event| {
            let manual = event.target_unchecked_into::<HtmlSelectElement>().value();
            let manual_key = (!manual.is_empty()).then_some(manual);
            emit(&action, Action::SetKeys { key: key.clone(), manual_key });
        })
    };
    html! {
        <>
            <div class="settings-row" title={view.title.clone()}>
                <label>{ label(t, "radarAutoShotLabel") }</label>
                { shot_button(&view, toggle, None) }
            </div>
            <div class="settings-row">
                <label for="auto-shot-key">{ label(t, "radarAutoShotKey") }</label>
                <select id="auto-shot-key" ref={auto_select} {disabled} onchange={change_auto}>
                    { shortcut_options(auto_key, manual_key.unwrap_or(game_key)) }
                </select>
            </div>
            <div class="settings-hint">{ &view.title }</div>
            <div class="settings-row">
                <label for="manual-shot-key">{ label(t, "radarManualShotKey") }</label>
                <select id="manual-shot-key" ref={manual_select} {disabled} onchange={change_manual}>
                    <option value="" selected={manual_key.is_none()} disabled={game_key == auto_key}>
                        { format!("{} ({game_key})", label(t, "radarManualShotDefault")) }
                    </option>
                    { shortcut_options(manual_key.unwrap_or(""), auto_key) }
                </select>
            </div>
            if settings.failed {
                <div class="settings-hint" role="status">{ label(t, "radarShotKeysFailed") }</div>
            }
        </>
    }
}
