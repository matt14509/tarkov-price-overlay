use serde::{Deserialize, Serialize};
use yew::prelude::*;

use crate::panels::{emit, label, rubles, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    ts: f64,
    item_id: Option<String>,
    name: Option<String>,
    short_name: Option<String>,
    raw: Option<String>,
    price: Option<f64>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Card {
    t: Text,
    entries: Vec<Entry>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Action {
    Clear,
    Lookup { name: Option<String>, id: Option<String> },
}

#[function_component]
pub fn History(props: &Props<Card>) -> Html {
    let t = &props.data.t;
    let clear = {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, Action::Clear))
    };
    html! {
        <div class="history-panel">
            <div class="history-header">
                <span>{ format!("{} ({})", label(t, "history"), props.data.entries.len()) }</span>
                if !props.data.entries.is_empty() {
                    <button type="button" class="reset-btn" onclick={clear} title={label(t, "clearHistory")}>{ label(t, "clear") }</button>
                }
            </div>
            if props.data.entries.is_empty() {
                <div class="history-empty">{ label(t, "historyEmpty") }</div>
            } else {
                <div class="history-list">
                    {for props.data.entries.iter().map(|entry| {
                        let action = props.action.clone();
                        let name = entry.name.clone();
                        let id = entry.item_id.clone();
                        let click = Callback::from(move |_| emit(&action, Action::Lookup { name: name.clone(), id: id.clone() }));
                        html! {
                            <button key={format!("{}:{}", entry.ts, entry.name.as_deref().unwrap_or_default())} type="button" class="history-row" onclick={click} title={entry.name.as_ref().or(entry.raw.as_ref()).cloned()}>
                                <span class="history-name">{ entry.short_name.as_ref().or(entry.name.as_ref()).or(entry.raw.as_ref()).map(String::as_str) }</span>
                                <span class="history-price">{ rubles(entry.price) }</span>
                            </button>
                        }
                    })}
                </div>
            }
        </div>
    }
}
