use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use web_sys::HtmlInputElement;
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
struct Round {
    id: Option<String>,
    name: String,
    short_name: String,
    penetration: f64,
    damage: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ammo {
    t: Text,
    rounds: Vec<Round>,
    item_name: Option<String>,
    pack_round_id: Option<String>,
    pack_round_name: Option<String>,
}

#[function_component]
pub fn AmmoMatrix(props: &Props<Ammo>) -> Html {
    let data = &props.data;
    let t = &data.t;
    html! {
        <div class="ammo-matrix">
            <div class="ammo-row ammo-row-head">
                <span class="ammo-name">{ label(t, "ammoName") }</span>
                <span class="ammo-pen" title={label(t, "ammoPenHint")}>{ label(t, "ammoColPen") }</span>
                <span class="ammo-dmg" title={label(t, "ammoDmgHint")}>{ label(t, "ammoColDmg") }</span>
                <span class="ammo-ac-head" title={label(t, "ammoAcHint")}>{ label(t, "ammoColAc") }</span>
            </div>
            {for data.rounds.iter().map(|round| {
                let matches_name = data.item_name.as_deref() == Some(round.name.as_str());
                let matches_pack = if let Some(id) = data.pack_round_id.as_ref().filter(|id| !id.is_empty()) {
                    round.id.as_ref() == Some(id)
                } else {
                    data.pack_round_name.as_ref().is_some_and(|name| !name.is_empty() && *name == round.name)
                };
                html! {
                    <div key={round.id.as_ref().unwrap_or(&round.name).clone()} class={classes!("ammo-row", (matches_name || matches_pack).then_some("ammo-row-current"))}>
                        <span class="ammo-name" data-fullname={round.name.clone()}>{ &round.short_name }</span>
                        <span class="ammo-pen">{ round.penetration }</span>
                        <span class="ammo-dmg">{ round.damage }</span>
                        <span class="ammo-ac">
                            {for (1..=6).map(|armor| {
                                // This is the original visual heuristic. In-game penetration depends on armor durability.
                                let (class, symbol) = if round.penetration >= f64::from(armor * 10) { ("ac-pass", "●") } else if round.penetration >= f64::from(armor * 7) { ("ac-mid", "◐") } else { ("ac-fail", "○") };
                                html! { <span key={armor} class={classes!("ac-cell", class)} title={format!("AC{armor}")}>{ symbol }</span> }
                            })}
                        </span>
                    </div>
                }
            })}
        </div>
    }
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Station {
    id: String,
    name: String,
    max_level: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Hideout {
    t: Text,
    stations: Vec<Station>,
    levels: HashMap<String, f64>,
    management: f64,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Change {
    Station { id: String, level: f64 },
    Management { level: f64 },
    Reset,
}

fn step(props: &Props<Hideout>, change: Change, disabled: bool, text: &'static str) -> Html {
    let callback = props.action.clone();
    let click = Callback::from(move |_| emit(&callback, change.clone()));
    html! { <button type="button" class="hd-step-btn" {disabled} onclick={click}>{ text }</button> }
}

#[function_component]
pub fn HideoutLevels(props: &Props<Hideout>) -> Html {
    let t = &props.data.t;
    let management = props.data.management;
    let enter_management = {
        let callback = props.action.clone();
        Callback::from(move |event: InputEvent| {
            let level = event.target_unchecked_into::<HtmlInputElement>().value().parse::<f64>().unwrap_or(0.0);
            emit(&callback, Change::Management { level });
        })
    };
    let reset = {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, Change::Reset))
    };
    html! {
        <details class="hideout-level-details" open={true}>
            <summary class="settings-section-header hideout-level-summary">{ label(t, "hideoutLevelSection") }</summary>
            <div class="settings-hint" style="color: var(--text-muted); margin-bottom: 4px">{ label(t, "hideoutLevelHint") }</div>
            if props.data.stations.is_empty() {
                <div class="settings-row"><span style="color: var(--text-muted); font-size: var(--card-fs-xs)">{ label(t, "hideoutStationsLoading") }</span></div>
            } else {
                <div class="hideout-level-grid">
                    {for props.data.stations.iter().map(|station| {
                        let level = props.data.levels.get(&station.id).copied().unwrap_or_default();
                        let max = station.max_level;
                        let completed = (level >= max).then_some("color: var(--text-disabled); text-decoration: line-through");
                        html! {
                            <div key={station.id.clone()} class="hideout-level-row">
                                <span class="hideout-level-name" title={station.name.clone()} style={completed}>{ &station.name }</span>
                                { step(props, Change::Station { id: station.id.clone(), level: (level - 1.0).max(0.0) }, level <= 0.0, "−") }
                                <span class="hideout-level-val">{ format!("{level}/{max}") }</span>
                                { step(props, Change::Station { id: station.id.clone(), level: (level + 1.0).min(max) }, level >= max, "+") }
                            </div>
                        }
                    })}
                </div>
                <div class="hideout-level-row" title={label(t, "hideoutMgmtHint")}>
                    <span class="hideout-level-name">{ label(t, "hideoutMgmtLevel") }</span>
                    { step(props, Change::Management { level: management - 1.0 }, management <= 0.0, "−") }
                    <input class="hideout-mgmt-input" type="number" min="0" max="51" value={management.to_string()} oninput={enter_management} />
                    { step(props, Change::Management { level: management + 1.0 }, management >= 51.0, "+") }
                </div>
                <div class="settings-hint" style="color: var(--text-muted)">{ label(t, "hideoutMgmtHint") }</div>
                <div class="settings-row" style="margin-top: 4px">
                    <label></label>
                    <button type="button" class="reset-btn" onclick={reset}>{ label(t, "hideoutLevelReset") }</button>
                </div>
            }
        </details>
    }
}
