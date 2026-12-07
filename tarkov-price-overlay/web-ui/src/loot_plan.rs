use std::collections::HashSet;

use js_sys::Promise;
use serde::{Deserialize, Serialize};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::panels::{act, emit, label, Props, Text};

const DETOUR: f64 = 1.3;
const SPEED: f64 = 3.5;
const LOOT_SECONDS: f64 = 20.0;

#[derive(Clone, PartialEq, Deserialize)]
struct Position {
    x: f64,
    z: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Stop {
    p: [f64; 3],
    #[serde(default)]
    name: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Plan {
    id: String,
    #[serde(default)]
    name: String,
    spawn: Option<String>,
    stops: Vec<Stop>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Warning {
    at: usize,
    kind: String,
    text: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct KeyNote {
    name: String,
    own: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    t: Text,
    plans: Vec<Plan>,
    plan: Option<Plan>,
    done: HashSet<usize>,
    here_id: Option<String>,
    me: Option<Position>,
    exit: Option<Stop>,
    warns: Vec<Warning>,
    keys: Vec<KeyNote>,
    auto_left_sec: Option<f64>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Select { id: String },
    New,
    Delete { id: String },
    Rename { name: String },
    AddMe,
    SetSpawn { id: Option<String> },
    Move { from: usize, to: usize },
    Remove { index: usize },
    ResetDone,
    Copy,
    Import { code: String },
}

#[derive(Clone, Copy, Default)]
struct Leg {
    distance: f64,
    seconds: f64,
}

impl Leg {
    fn advance(self, from: (f64, f64), to: &[f64; 3]) -> Self {
        let leg = (to[0] - from.0).hypot(to[2] - from.1) * DETOUR;
        Self { distance: self.distance + leg, seconds: self.seconds + leg / SPEED }
    }

    fn metres(self) -> String {
        format!("{}m", self.distance.round())
    }
}

fn route(card: &Card, plan: &Plan) -> (Vec<Option<Leg>>, Option<Leg>, f64) {
    let mut origin = card.me.as_ref().map(|position| (position.x, position.z));
    let mut elapsed = Leg::default();
    let legs = plan.stops.iter().enumerate().map(|(index, stop)| {
        if card.done.contains(&index) {
            return None;
        }
        if let Some(from) = origin {
            elapsed = elapsed.advance(from, &stop.p);
        }
        let arrival = elapsed;
        elapsed.seconds += LOOT_SECONDS;
        origin = Some((stop.p[0], stop.p[2]));
        Some(arrival)
    }).collect();
    let exit = card.exit.as_ref().zip(origin).map(|(exit, from)| elapsed.advance(from, &exit.p));
    (legs, exit, exit.map_or(0.0, |exit| (exit.seconds - elapsed.seconds).max(0.0)))
}

fn button(props: &Props<Card>, action: Action, key: &str) -> Html {
    let callback = props.action.clone();
    let click = Callback::from(move |_| emit(&callback, action.clone()));
    html! { <button type="button" onclick={click}>{ label(&props.data.t, key) }</button> }
}

fn stop_control(props: &Props<Card>, action: Action, disabled: bool, icon: &'static str, description: &'static str) -> Html {
    let callback = props.action.clone();
    let click = Callback::from(move |_| emit(&callback, action.clone()));
    html! { <button type="button" onclick={click} {disabled} aria-label={description}>{ icon }</button> }
}

#[function_component]
pub fn PlanPanel(props: &Props<Card>) -> Html {
    let card = &props.data;
    let t = &card.t;
    let code = use_state(String::new);
    let note = use_state(String::new);
    let minutes = use_state(String::new);
    let select = {
        let action = props.action.clone();
        Callback::from(move |event: Event| emit(&action, Action::Select { id: event.target_unchecked_into::<HtmlSelectElement>().value() }))
    };
    let write_code = {
        let code = code.clone();
        Callback::from(move |event: InputEvent| code.set(event.target_unchecked_into::<HtmlInputElement>().value()))
    };
    let import = {
        let action = props.action.clone();
        let code = code.clone();
        let note = note.clone();
        let bad_code = label(t, "radarPlanBadCode");
        Callback::from(move |_| {
            if act(&action, Action::Import { code: (*code).clone() }).ok().and_then(|value| value.as_bool()) == Some(true) {
                code.set(String::new());
                note.set(String::new());
            } else {
                note.set(bad_code.clone());
            }
        })
    };
    let selected = card.plan.as_ref().map(|plan| plan.id.as_str()).unwrap_or_default();
    html! {
        <div class="radar-planpanel">
            <div class="radar-planrow">
                <select onchange={select} aria-label={label(t, "radarPlan")}>
                    <option value="" selected={selected.is_empty()}>{ label(t, "radarPlanNone") }</option>
                    {for card.plans.iter().map(|plan| {
                        let name = if plan.name.is_empty() { label(t, "radarPlan") } else { plan.name.clone() };
                        let flag = if plan.spawn.as_ref().is_some_and(|spawn| !spawn.is_empty()) { " ⚑" } else { "" };
                        html! { <option key={plan.id.clone()} value={plan.id.clone()} selected={plan.id == selected}>{ format!("{name}{flag} ({})", plan.stops.len()) }</option> }
                    })}
                </select>
                { button(props, Action::New, "radarPlanNew") }
                if let Some(plan) = &card.plan {
                    { button(props, Action::Delete { id: plan.id.clone() }, "radarPlanDel") }
                }
            </div>
            if let Some(plan) = &card.plan {
                { plan_details(props, plan, minutes, note.clone()) }
            }
            <div class="radar-planrow">
                <input value={(*code).clone()} placeholder={label(t, "radarPlanPasteHint")} oninput={write_code} />
                <button type="button" disabled={code.trim().is_empty()} onclick={import}>{ label(t, "radarPlanPaste") }</button>
            </div>
            if !note.is_empty() {
                <div class="radar-planhint">{ &*note }</div>
            }
        </div>
    }
}

fn plan_details(props: &Props<Card>, plan: &Plan, minutes: UseStateHandle<String>, note: UseStateHandle<String>) -> Html {
    let card = &props.data;
    let t = &card.t;
    let (legs, exit_leg, exit_seconds) = route(card, plan);
    let budget = minutes.parse::<u32>().ok().filter(|minutes| *minutes > 0).map(|minutes| f64::from(minutes) * 60.0).or(card.auto_left_sec);
    let total = exit_leg.or_else(|| legs.iter().rev().find_map(|leg| *leg));
    let next = legs.iter().position(Option::is_some);
    let rename = {
        let action = props.action.clone();
        Callback::from(move |event: InputEvent| emit(&action, Action::Rename { name: event.target_unchecked_into::<HtmlInputElement>().value() }))
    };
    let write_minutes = {
        let minutes = minutes.clone();
        Callback::from(move |event: InputEvent| minutes.set(event.target_unchecked_into::<HtmlInputElement>().value().chars().filter(char::is_ascii_digit).take(2).collect()))
    };
    let copy = {
        let action = props.action.clone();
        let copied = label(t, "radarPlanCopied");
        Callback::from(move |_| {
            if let Ok(result) = act(&action, Action::Copy) {
                let note = note.clone();
                let copied = copied.clone();
                spawn_local(async move {
                    let success = JsFuture::from(Promise::resolve(&result)).await.ok().and_then(|value| value.as_bool()) == Some(true);
                    note.set(if success { copied } else { String::new() });
                });
            }
        })
    };
    let budget_hint = card.auto_left_sec.map_or_else(|| label(t, "radarPlanBudget"), |seconds| label(t, "radarPlanBudgetAuto").replacen("{t}", &(seconds / 60.0).round().max(1.0).to_string(), 1));
    let spawn = plan.spawn.as_ref().filter(|spawn| !spawn.is_empty());
    html! {
        <>
            <div class="radar-planrow">
                <input value={plan.name.clone()} maxlength="60" placeholder={label(t, "radarPlanName")} oninput={rename} />
                if card.me.is_some() {
                    { button(props, Action::AddMe, "radarPlanAddMe") }
                }
            </div>
            <div class="radar-planrow radar-planspawn">
                <span>{ label(t, if spawn.is_some() { "radarPlanSpawnOn" } else { "radarPlanSpawnOff" }) }</span>
                if let Some(here) = card.here_id.as_ref().filter(|here| Some(*here) != spawn) {
                    { button(props, Action::SetSpawn { id: Some(here.clone()) }, "radarPlanSpawnHere") }
                }
                if spawn.is_some() {
                    { button(props, Action::SetSpawn { id: None }, "radarPlanSpawnClear") }
                }
            </div>
            if plan.stops.is_empty() {
                <div class="radar-planhint">{ label(t, "radarPlanEmpty") }</div>
            } else {
                <ol class="radar-planstops">
                    {for plan.stops.iter().enumerate().map(|(index, stop)| {
                        let late = legs[index].zip(budget).is_some_and(|(leg, budget)| leg.seconds + LOOT_SECONDS + exit_seconds > budget);
                        let status = if card.done.contains(&index) { Some("done") } else if late { Some("late") } else if next == Some(index) { Some("next") } else { None };
                        html! {
                            <li key={index} class={classes!(status)}>
                                <span class="nm">{ if stop.name.is_empty() { "—" } else { &stop.name } }</span>
                                if let Some(leg) = legs[index].filter(|_| card.me.is_some()) {
                                    <span class="d">{ leg.metres() }</span>
                                }
                                if late {
                                    <span class="d" title={label(t, "radarPlanLate")}>{ "⏱" }</span>
                                }
                                if let Some(warning) = card.warns.iter().find(|warning| warning.at == index && warning.kind == "boss") {
                                    <span class="d" title={warning.text.clone()}>{ "☠" }</span>
                                }
                                { stop_control(props, Action::Move { from: index, to: index.saturating_sub(1) }, index == 0, "▲", "up") }
                                { stop_control(props, Action::Move { from: index, to: index + 1 }, index + 1 == plan.stops.len(), "▼", "down") }
                                { stop_control(props, Action::Remove { index }, false, "✕", "remove") }
                            </li>
                        }
                    })}
                </ol>
            }
            if let Some(exit) = &card.exit {
                <div class="radar-planexit">
                    { "➜ " }{ label(t, "radarPlanExit") }{ ": " }<b>{ &exit.name }</b>
                    { exit_leg.filter(|_| card.me.is_some()).map(|leg| format!(" · {}", leg.metres())) }
                </div>
            }
            if let Some(total) = total.filter(|_| card.me.is_some()) {
                <div class="radar-planhint">{ label(t, "radarPlanTotal").replacen("{m}", &total.distance.round().to_string(), 1).replacen("{t}", &(total.seconds / 60.0).round().max(1.0).to_string(), 1) }</div>
            }
            if !card.keys.is_empty() {
                <div class="radar-plankeys">
                    { "🔑 " }{ label(t, "radarPlanKeys") }{ ": " }
                    {for card.keys.iter().enumerate().map(|(index, key)| html! {
                        <span class={classes!(key.own.then_some("own"))}>{ (index != 0).then_some(", ") }{ &key.name }{ key.own.then_some(" ✓") }</span>
                    })}
                </div>
            }
            {for card.warns.iter().map(|warning| {
                let description = if warning.kind == "mine" {
                    let end = if warning.at + 2 > plan.stops.len() { label(t, "radarPlanExit") } else { (warning.at + 2).to_string() };
                    format!("⚠ {}→{end}: {}", warning.at + 1, warning.text)
                } else {
                    format!("☠ {}: {} — {}", warning.at + 1, label(t, "radarPlanWarnBoss"), warning.text)
                };
                html! { <div class="radar-planwarn">{ description }</div> }
            })}
            <div class="radar-planrow">
                <input class="mins" inputmode="numeric" value={(*minutes).clone()} placeholder={budget_hint} oninput={write_minutes} />
                if !card.done.is_empty() {
                    { button(props, Action::ResetDone, "radarPlanReset") }
                }
                <button type="button" onclick={copy}>{ label(t, "radarPlanCopy") }</button>
            </div>
        </>
    }
}
