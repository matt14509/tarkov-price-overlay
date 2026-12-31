use serde::{Deserialize, Serialize};
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::{HtmlElement, ResizeObserver};
use yew::prelude::*;

use crate::panels::{emit, icon, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
struct Quest {
    id: String,
    name: String,
    story: Option<String>,
    objective: Option<String>,
    cand: Option<u32>,
    keys: Option<Vec<String>>,
    flags: Vec<String>,
    slug: Option<String>,
    #[serde(default)]
    reference: bool,
    pinned: bool,
    #[serde(default)]
    text_only: bool,
    dist: Option<f64>,
    rel: Option<f64>,
    dy: Option<f64>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Hidden {
    id: String,
    name: Option<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestList {
    t: Text,
    fit: bool,
    quests: Vec<Quest>,
    hidden: Vec<Hidden>,
    show_hidden: bool,
    focus_count: usize,
    has_heading: bool,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Guide { slug: String },
    Reference { id: String },
    Pin { id: String },
    Hide { id: String, name: String },
    Restore { id: String },
    RestoreAll,
    ClearFocus,
    ToggleHidden,
}

fn measure(list: &NodeRef, cut: &UseStateHandle<usize>) {
    let Some(list) = list.cast::<HtmlElement>() else {
        return;
    };
    let Ok(rows) = list.query_selector_all("[data-row='1']") else {
        return;
    };
    let height = list.client_height();
    for index in 0..rows.length() {
        if let Some(row) = rows.item(index).and_then(|row| row.dyn_into::<HtmlElement>().ok()) {
            let limit = if index + 1 == rows.length() { height } else { height - 22 };
            if row.offset_top() + row.offset_height() > limit {
                cut.set(index as usize);
                return;
            }
        }
    }
    cut.set(rows.length() as usize);
}

fn quest_row(props: &Props<QuestList>, quest: &Quest) -> Html {
    let t = &props.data.t;
    let story = quest.story.as_ref().is_some_and(|s| !s.is_empty());
    let hide = {
        let callback = props.action.clone();
        let id = quest.id.clone();
        let name = quest.objective.as_ref().filter(|objective| story && !objective.is_empty()).map_or_else(|| quest.name.clone(), |objective| format!("{} · {objective}", quest.name));
        Callback::from(move |_| emit(&callback, Action::Hide { id: id.clone(), name: name.clone() }))
    };
    let pin = {
        let callback = props.action.clone();
        let id = quest.id.clone();
        Callback::from(move |_| emit(&callback, Action::Pin { id: id.clone() }))
    };
    html! {
        <div class="radar-row">
            <span class="radar-dot" style={if story { "background:#d6a6ff" } else { "background:var(--gold-bright)" }} />
            <span class="radar-name">
                <span class="radar-kind">{ label(t, if story { "radarStory" } else { "radarQuest" }) }</span>{ " " }{ &quest.name }
                if let Some(objective) = quest.objective.as_ref().filter(|objective| !objective.is_empty()) {
                    <span class="radar-sub">{ objective }</span>
                }
                if let Some(cand) = quest.cand {
                    <span class="radar-flag">{ label(t, "radarCand").replacen("{n}", &cand.to_string(), 1) }</span>
                }
                {for quest.keys.iter().flatten().map(|key| html! {
                    <span key={key.clone()} class="radar-flag radar-key" title={label(t, "radarKeyNeeded")}>
                        { " " }
                        <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true">
                            <circle cx="5.5" cy="10.5" r="3" /><path d="M7.6 8.4 14 2M11 5l2 2M9 7l1.5 1.5" />
                        </svg>
                        { " " }{ key }
                    </span>
                })}
                {for quest.flags.iter().map(|flag| html! { <span key={flag.clone()} class="radar-flag">{ " " }{ flag }</span> })}
                if quest.reference || quest.slug.as_ref().is_some_and(|slug| !slug.is_empty()) {
                    <button type="button" class="radar-hide radar-guide" title={label(t, if quest.reference { "refTitle" } else { "radarOpenGuide" })}
                        aria-label={label(t, if quest.reference { "refTitle" } else { "radarOpenGuide" })}
                        onclick={{
                            let callback = props.action.clone();
                            let action = if quest.reference { Action::Reference { id: quest.id.clone() } }
                                else { Action::Guide { slug: quest.slug.clone().unwrap_or_default() } };
                            Callback::from(move |_| emit(&callback, &action))
                        }}>
                        { icon("M2.5 2.5h4A1.5 1.5 0 0 1 8 4v9.5a1.5 1.5 0 0 0-1.5-1.5h-4zM13.5 2.5h-4A1.5 1.5 0 0 0 8 4v9.5a1.5 1.5 0 0 1 1.5-1.5h4z") }
                    </button>
                }
                if !quest.text_only {
                    <button type="button" class={classes!("radar-qpin", quest.pinned.then_some("on"))} aria-pressed={quest.pinned.to_string()}
                        title={label(t, "radarArrowPinOn")} aria-label={label(t, "radarArrowPinOn")} onclick={pin}>{ "➤" }</button>
                }
                <button type="button" class="radar-hide" title={label(t, "radarHideQuest")} aria-label={label(t, "radarHideQuest")} onclick={hide}>{ icon("M4 4l8 8M12 4l-8 8") }</button>
            </span>
            if let Some(dist) = quest.dist {
                <span class="radar-dist">{ format!("{}m", dist.round()) }</span>
            }
            if let Some(rel) = quest.rel.filter(|_| props.data.has_heading) {
                <span class="radar-arrow" style={format!("transform:rotate({rel}deg)")} aria-hidden="true">{ "↑" }</span>
            }
            if let Some(dy) = quest.dy.filter(|dy| dy.abs() >= 2.5) {
                <span class={classes!("radar-dy", if dy > 0.0 { "up" } else { "down" })}>
                    { if dy > 0.0 { "▲" } else { "▼" } }{ format!("{}m", dy.abs().round()) }
                </span>
            }
        </div>
    }
}

#[function_component]
pub fn MapQuests(props: &Props<QuestList>) -> Html {
    let t = &props.data.t;
    let list = use_node_ref();
    let cut = use_state_eq(|| props.data.quests.len());
    let fit = props.data.fit;
    {
        let list = list.clone();
        let cut = cut.clone();
        use_effect(move || {
            if fit {
                measure(&list, &cut);
            }
        });
    }
    {
        let list = list.clone();
        let cut = cut.clone();
        use_effect_with(fit, move |fit| {
            let observer = list.cast::<HtmlElement>().filter(|_| *fit).and_then(|element| {
                let callback = Closure::wrap(Box::new(move || measure(&list, &cut)) as Box<dyn FnMut()>);
                let observer = ResizeObserver::new(callback.as_ref().unchecked_ref()).ok()?;
                observer.observe(&element);
                Some((observer, callback))
            });
            move || {
                if let Some((observer, _callback)) = observer {
                    observer.disconnect();
                }
            }
        });
    }
    let button = |action: fn() -> Action| {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, action()))
    };
    let focus = html! {
        if props.data.focus_count > 0 {
            <div class="radar-arrowbar">
                <span>{ format!("{}: {}", label(t, "radarArrowPickBtn"), props.data.focus_count) }</span>
                <button type="button" class="radar-link" onclick={button(|| Action::ClearFocus)}>{ label(t, "radarArrowReset") }</button>
            </div>
        }
    };
    let hidden = html! {
        if !props.data.hidden.is_empty() {
            <div class="radar-hidden">
                <button type="button" class="radar-link" aria-expanded={props.data.show_hidden.to_string()} onclick={button(|| Action::ToggleHidden)}>
                    { label(t, "radarHiddenQuests").replacen("{n}", &props.data.hidden.len().to_string(), 1) }
                    { if props.data.show_hidden { " ▴" } else { " ▾" } }
                </button>
                if props.data.show_hidden {
                    {for props.data.hidden.iter().map(|quest| {
                        let callback = props.action.clone();
                        let id = quest.id.clone();
                        let restore = Callback::from(move |_| emit(&callback, Action::Restore { id: id.clone() }));
                        html! {
                            <div key={quest.id.clone()} class="radar-hidden-row">
                                <span class="radar-name">{ quest.name.as_deref() }</span>
                                <button type="button" class="radar-link" onclick={restore}>{ label(t, "radarRestore") }</button>
                            </div>
                        }
                    })}
                    <button type="button" class="radar-link" onclick={button(|| Action::RestoreAll)}>{ label(t, "radarRestoreAll") }</button>
                }
            </div>
        }
    };
    if fit {
        let more = props.data.quests.len().saturating_sub(*cut);
        html! {
            <>
                { focus }
                <div class="radar-list radar-fit" ref={list}>
                    {for props.data.quests.iter().enumerate().map(|(index, quest)| html! {
                        <div key={index} data-row="1" style={(index >= *cut).then_some("visibility:hidden")}>{ quest_row(props, quest) }</div>
                    })}
                    if more > 0 {
                        <div class="radar-fit-more">{ label(t, "radarMoreOnMap").replacen("{n}", &more.to_string(), 1) }</div>
                    }
                </div>
                { hidden }
            </>
        }
    } else {
        html! {
            <div class="radar-list">
                { focus }
                {for props.data.quests.iter().map(|quest| quest_row(props, quest))}
                { hidden }
            </div>
        }
    }
}
