use std::collections::HashMap;
use std::rc::Rc;

use gloo_net::http::Request;
use js_sys::Function;
use serde::Deserialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::Element;
use yew::prelude::*;
use yew::AppHandle;

type Strings = HashMap<String, String>;

#[derive(Properties, PartialEq, Clone)]
struct Inputs {
    strings: Rc<Strings>,
    endpoint: Function,
    record: Function,
}

#[derive(Deserialize)]
struct SetupReport {
    #[serde(default)]
    items: Vec<Check>,
}

#[derive(Clone, Deserialize)]
struct Check {
    id: String,
    ok: Option<bool>,
    #[serde(default)]
    n: u64,
    #[serde(default)]
    wrong_tool: bool,
    #[serde(default)]
    steam: bool,
}

impl Check {
    fn status(&self) -> (&'static str, &'static str) {
        match self.ok {
            Some(false) => ("bad", "⚠"),
            Some(true) => ("ok", "✓"),
            None => ("unk", "?"),
        }
    }

    fn advice<'a>(&self, strings: &'a Strings) -> &'a str {
        match (self.id.as_str(), self.ok) {
            ("shots_named", _) if self.wrong_tool => text(strings, "setupFix_shots_wrong"),
            ("install", Some(true)) if self.steam => text(strings, "setupNote_steam"),
            (_, Some(false)) => text(strings, &format!("setupFix_{}", self.id)),
            _ => "",
        }
    }
}

fn text<'a>(strings: &'a Strings, key: &str) -> &'a str {
    strings.get(key).map(String::as_str).unwrap_or_default()
}

fn record(callback: &Function, key: &str) {
    let _ = callback.call1(&JsValue::UNDEFINED, &JsValue::from_str(key));
}

async fn run_check(endpoint: &Function) -> Option<SetupReport> {
    let url = endpoint.call0(&JsValue::UNDEFINED).ok()?.as_string()?;
    let response = Request::get(&url).send().await.ok()?;
    if !response.ok() {
        return None;
    }
    response.json().await.ok()
}

#[function_component]
fn SetupCheck(props: &Inputs) -> Html {
    let items = use_state(|| None::<Vec<Check>>);
    let busy = use_state(|| false);
    let failed = use_state(|| false);
    let run = {
        let endpoint = props.endpoint.clone();
        let stats = props.record.clone();
        let items = items.clone();
        let busy = busy.clone();
        let failed = failed.clone();
        Callback::from(move |_: MouseEvent| {
            if *busy {
                return;
            }
            busy.set(true);
            failed.set(false);
            record(&stats, "sck");
            let endpoint = endpoint.clone();
            let stats = stats.clone();
            let items = items.clone();
            let busy = busy.clone();
            let failed = failed.clone();
            spawn_local(async move {
                if let Some(report) = run_check(&endpoint).await {
                    if report.items.iter().any(|check| check.ok == Some(false)) {
                        record(&stats, "scf");
                    }
                    items.set(Some(report.items));
                } else {
                    failed.set(true);
                }
                busy.set(false);
            });
        })
    };
    html! {
        <div class="setup-check">
            <button type="button" class="reset-btn" onclick={run} disabled={*busy}>{ text(&props.strings, if *busy { "setupRunning" } else { "setupRun" }) }</button>
            if *failed {
                <div class="setup-row bad" role="status">{ text(&props.strings, "setupErr") }</div>
            }
            if let Some(items) = &*items {
                <ul>
                    {for items.iter().map(|check| {
                        let (class, symbol) = check.status();
                        let label = props.strings.get(&format!("setup_{}", check.id)).unwrap_or(&check.id);
                        let suffix = (check.id == "shots_named" && check.n > 0).then(|| format!(" ({})", check.n));
                        let advice = check.advice(&props.strings);
                        html! {
                            <li key={check.id.clone()} class={class}>
                                <span class="mk">{ symbol }</span>
                                <span class="nm">{ label }{ suffix }</span>
                                if !advice.is_empty() {
                                    <div class="fx">{ advice }</div>
                                }
                            </li>
                        }
                    })}
                    <li class="unk"><span class="mk">{ "i" }</span><span class="nm">{ text(&props.strings, "setup_admin") }</span></li>
                </ul>
            }
        </div>
    }
}

#[wasm_bindgen]
pub struct SetupCheckHandle {
    view: Option<AppHandle<SetupCheck>>,
    props: Inputs,
}

#[wasm_bindgen]
impl SetupCheckHandle {
    pub fn update(&mut self, strings: JsValue) -> Result<(), JsValue> {
        self.props.strings = Rc::new(serde_wasm_bindgen::from_value(strings)?);
        if let Some(view) = self.view.as_mut() {
            view.update(self.props.clone());
        }
        Ok(())
    }
}

impl Drop for SetupCheckHandle {
    fn drop(&mut self) {
        if let Some(view) = self.view.take() {
            view.destroy();
        }
    }
}

#[wasm_bindgen]
pub fn mount_setup_check(host: Element, strings: JsValue, endpoint: Function, record: Function) -> Result<SetupCheckHandle, JsValue> {
    let props = Inputs { strings: Rc::new(serde_wasm_bindgen::from_value(strings)?), endpoint, record };
    let view = yew::Renderer::<SetupCheck>::with_root_and_props(host, props.clone()).render();
    Ok(SetupCheckHandle { view: Some(view), props })
}
