use std::{cell::Cell, collections::HashSet, rc::Rc};

use indexmap::IndexMap;
use js_sys::Function;
use serde::Deserialize;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlSelectElement;
use yew::prelude::*;

use crate::panels::{emit, label, Text};
use crate::raid_prep::{boss_text, BossZone, Target};

use super::{link, Action, Entry, Location, Objective, Selection, Source};

#[derive(Clone, PartialEq, Deserialize)]
struct MapChoice {
    slug: String,
    name: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Supplies {
    choices: Vec<Entry>,
    count: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Quest {
    entry: Entry,
    #[serde(default)]
    trader: Option<String>,
    locations: Vec<Location>,
    keys: Vec<Vec<Entry>>,
    supplies: Vec<Supplies>,
    objectives: Vec<Objective>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Exit {
    #[serde(flatten)]
    target: Target,
    location: Location,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Plan {
    slug: String,
    raid_min: Option<f64>,
    quests: Vec<Quest>,
    exits: Vec<Exit>,
    bosses: Vec<BossZone>,
    mines: usize,
    snipers: usize,
    partial: bool,
}

#[derive(Deserialize)]
struct Response {
    maps: Vec<MapChoice>,
    plan: Option<Plan>,
}

#[derive(Clone, PartialEq, Properties)]
pub(super) struct RaidProps {
    pub t: Text,
    pub(super) source: Source,
    pub initial_map: Option<String>,
    pub action: Function,
    pub(super) on_entry: Callback<Selection>,
}

fn map_action(action: &Function, event: Action) -> Callback<MouseEvent> {
    let callback = action.clone();
    Callback::from(move |_| emit(&callback, event.clone()))
}

fn choices(entries: &[Entry], t: &Text, on_entry: &Callback<Selection>) -> Html {
    html! {
        {for entries.iter().enumerate().map(|(i, entry)| html! {
            <>if i > 0 { { " " }{ label(t, "refOr") }{ " " } }{ link(entry, on_entry) }</>
        })}
    }
}

fn packing(props: &RaidProps, quests: &[&Quest], exits: &[&Exit]) -> Html {
    let t = &props.t;
    let mut keys = IndexMap::new();
    let mut supplies = IndexMap::new();
    for quest in quests {
        for group in &quest.keys {
            let ids: Vec<_> = group.iter().map(|entry| &entry.selection.id).collect();
            keys.entry(ids).or_insert(group);
        }
        for supply in &quest.supplies {
            let ids: Vec<_> = supply.choices.iter().map(|entry| &entry.selection.id).collect();
            let (_, count) = supplies.entry(ids).or_insert((&supply.choices, 0.0));
            *count += supply.count;
        }
    }
    let reminders: Vec<_> = [("flare", "radarPrepFlare"), ("climb", "radarPrepClimb")].into_iter()
        .filter_map(|(tag, key)| exits.iter().any(|exit| exit.target.has_condition(tag)).then_some(key)).collect();
    if keys.is_empty() && supplies.is_empty() && reminders.is_empty() {
        return Html::default();
    }

    html! {
        <section class="reference-raid-section">
            <h3>{ label(t, "radarPrepBring") }</h3>
            if !keys.is_empty() {
                <h4>{ label(t, "radarPrepQuestKeys") }</h4>
                <ul>{for keys.values().map(|group| html! { <li>{ choices(group, t, &props.on_entry) }</li> })}</ul>
            }
            if !supplies.is_empty() {
                <h4>{ label(t, "refRaidSupplies") }</h4>
                <ul>{for supplies.values().map(|(items, count)| html! {
                    <li>{ choices(items, t, &props.on_entry) }{ format!(" ×{count}") }</li>
                })}</ul>
            }
            if !reminders.is_empty() {
                <ul>{for reminders.into_iter().map(|key| html! { <li>{ label(t, key) }</li> })}</ul>
            }
        </section>
    }
}

fn quest_row(props: &RaidProps, quest: &Quest, excluded: &UseStateHandle<HashSet<String>>) -> Html {
    let id = &quest.entry.selection.id;
    let checked = !excluded.contains(id);
    let toggle = {
        let excluded = excluded.clone();
        let id = id.clone();
        Callback::from(move |_| {
            let mut next = (*excluded).clone();
            if !next.remove(&id) {
                next.insert(id.clone());
            }
            excluded.set(next);
        })
    };
    let t = &props.t;
    html! {
        <li key={id.clone()} class="reference-raid-quest">
            <div class="reference-raid-quest-head">
                <input type="checkbox" {checked} onchange={toggle} aria-label={quest.entry.name.clone()} />
                { link(&quest.entry, &props.on_entry) }
                if let Some(trader) = quest.trader.as_deref().filter(|name| !name.is_empty()) {
                    <span class="reference-raid-quest-trader">{ trader }</span>
                }
                if !quest.keys.is_empty() {
                    <span class="reference-raid-quest-keys">
                        { "🔑 " }
                        {for quest.keys.iter().enumerate().map(|(i, group)| html! {
                            <>if i > 0 { { ", " } }{ choices(group, t, &props.on_entry) }</>
                        })}
                    </span>
                }
            </div>
            if !quest.objectives.is_empty() || !quest.locations.is_empty() {
                <details>
                    <summary>{ label(t, "refObjectives") }</summary>
                    if !quest.objectives.is_empty() {
                        <ul>{for quest.objectives.iter().map(|objective| html! {
                            <li>{ &objective.name }
                                if objective.optional { <small>{ " · " }{ label(t, "refOptional") }</small> }
                            </li>
                        })}</ul>
                    }
                    <div class="reference-locations">
                        {for quest.locations.iter().map(|point| html! {
                            <button type="button" onclick={map_action(&props.action, Action::Map { location: point.clone() })}>{ &point.name }<span aria-hidden="true">{ "↗" }</span></button>
                        })}
                    </div>
                </details>
            }
        </li>
    }
}

#[function_component]
pub(super) fn RaidPanel(props: &RaidProps) -> Html {
    let selected = use_state(|| props.initial_map.clone().unwrap_or_default());
    let maps = use_state(Vec::<MapChoice>::new);
    let plan = use_state(|| None::<Option<Plan>>);
    let failed = use_state(|| false);
    let attempt = use_state(|| 0u32);
    let excluded = use_state(HashSet::<String>::new);
    let side = use_state(|| "pmc");
    {
        let maps = maps.clone();
        let plan = plan.clone();
        let failed = failed.clone();
        use_effect_with((props.source.clone(), (*selected).clone(), *attempt), move |(source, slug, _)| {
            let pending = Rc::new(Cell::new(true));
            let active = pending.clone();
            let (source, slug) = (source.clone(), slug.clone());
            plan.set(None);
            failed.set(false);
            spawn_local(async move {
                let response = source.get::<Response>("raid", &[("map", &slug)]).await;
                if !active.get() {
                    return;
                }
                match response {
                    Ok(response) => {
                        maps.set(response.maps);
                        plan.set(Some(response.plan));
                    }
                    Err(()) => failed.set(true),
                }
            });
            move || pending.set(false)
        });
    }
    let choose_map = {
        let selected = selected.clone();
        let excluded = excluded.clone();
        Callback::from(move |event: Event| {
            excluded.set(HashSet::new());
            selected.set(event.target_unchecked_into::<HtmlSelectElement>().value());
        })
    };
    let retry = Callback::from(move |_| attempt.set(*attempt + 1));
    let summary = plan.as_ref().and_then(Option::as_ref);
    let value = summary.map_or(selected.as_str(), |plan| plan.slug.as_str());
    let included: Vec<_> = summary.iter().flat_map(|plan| &plan.quests)
        .filter(|quest| !excluded.contains(&quest.entry.selection.id)).collect();
    let exits: Vec<_> = summary.iter().flat_map(|plan| &plan.exits)
        .filter(|exit| exit.target.is_exit(Some(*side))).collect();
    let t = &props.t;
    html! {
        <div class="reference-raid">
            <div class="reference-raid-controls">
                <label>{ label(t, "refRaidMap") }
                    <select value={value.to_owned()} onchange={choose_map}>
                        <option value="" selected={value.is_empty() || !maps.iter().any(|map| map.slug == value)}>{ label(t, "refRaidChooseMap") }</option>
                        {for maps.iter().map(|map| html! { <option key={map.slug.clone()} value={map.slug.clone()} selected={map.slug == value}>{ &map.name }</option> })}
                    </select>
                </label>
                if let Some(plan) = summary {
                    <button type="button" onclick={map_action(&props.action, Action::MapOverview { map: plan.slug.clone() })}>{ label(t, "refRaidOpenMap") }</button>
                }
            </div>
            if *failed {
                <div class="reference-notice" role="status">{ label(t, "refRaidUnavailable") } <button type="button" onclick={retry}>{ label(t, "refRetry") }</button></div>
            } else if let Some(plan) = summary {
                if let Some(minutes) = plan.raid_min.filter(|n| *n > 0.) {
                    <p class="reference-muted">{ label(t, "radarPrepRaid").replace("{n}", &minutes.to_string()) }</p>
                }
                if plan.partial {
                    <p class="reference-muted" role="status">{ label(t, "refPartial") }</p>
                }
                <section class="reference-raid-section">
                    <h3>{ label(t, "refRaidQuests") }</h3>
                    if plan.quests.is_empty() {
                        <p class="reference-muted">{ label(t, "refRaidNoQuests") }</p>
                    } else {
                        <ul class="reference-raid-list">{for plan.quests.iter().map(|quest| quest_row(props, quest, &excluded))}</ul>
                    }
                </section>
                { packing(props, &included, &exits) }
                <section class="reference-raid-section">
                    <h3>{ label(t, "refRaidPossibleExits") }</h3>
                    <div class="reference-filters" role="group" aria-label={label(t, "refRaidPossibleExits")}>
                        {for [("pmc", "radarSidePmc"), ("scav", "radarSideScav")].into_iter().map(|(value, key)| {
                            let side_state = side.clone();
                            let onclick = Callback::from(move |_| side_state.set(value));
                            html! { <button type="button" aria-pressed={(*side == value).to_string()} {onclick}>{ label(t, key) }</button> }
                        })}
                    </div>
                    if exits.is_empty() {
                        <p class="reference-muted">{ label(t, "radarPrepNoData") }</p>
                    } else {
                        <ul class="reference-raid-list">{for exits.iter().map(|exit| {
                            let conditions = exit.target.conditions(t);
                            html! {
                                <li class="reference-raid-exit">
                                    <button class="reference-link" type="button" onclick={map_action(&props.action, Action::Map { location: exit.location.clone() })}>{ &exit.location.name }</button>
                                    if !conditions.is_empty() { <small>{ conditions.join(" · ") }</small> }
                                </li>
                            }
                        })}</ul>
                    }
                </section>
                <section class="reference-raid-section">
                    <h3>{ label(t, "radarPrepDanger") }</h3>
                    <p>{ boss_text(t, &plan.bosses, plan.mines, plan.snipers) }</p>
                </section>
            } else if plan.is_none() {
                <p class="reference-muted" role="status">{ label(t, "refRaidLoading") }</p>
            }
        </div>
    }
}
