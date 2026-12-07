use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use web_sys::HtmlSelectElement;
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiniMap {
    t: Text,
    size: f64,
    min: f64,
    max: f64,
    drag: bool,
    separate: bool,
    empty: Option<String>,
    badge: Option<Badge>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Badge {
    title: String,
    text: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum MiniAction {
    Drag,
    Resize { size: f64 },
    Close,
}

#[function_component]
pub fn MiniControls(props: &Props<MiniMap>) -> Html {
    let t = &props.data.t;
    let step = |delta: f64| {
        let callback = props.action.clone();
        let size = (props.data.size + delta).clamp(props.data.min, props.data.max);
        Callback::from(move |_| emit(&callback, MiniAction::Resize { size }))
    };
    let drag = {
        let callback = props.action.clone();
        let allowed = props.data.drag;
        Callback::from(move |event: MouseEvent| {
            if allowed && event.button() == 0 && event.detail() == 1 {
                emit(&callback, MiniAction::Drag);
            }
        })
    };
    let close = {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, MiniAction::Close))
    };
    let close_hint = label(t, if props.data.separate { "radarMiniWithWideOff" } else { "radarMiniExpand" });
    html! {
        <>
            if let Some(message) = &props.data.empty {
                <div class="radar-mini-msg" style={format!("width: {}px; height: {}px", props.data.size, (props.data.size * 0.5).round())}>{ message }</div>
            }
            if let Some(badge) = &props.data.badge {
                <div class="radar-mini-stale" title={badge.title.clone()}>{ &badge.text }</div>
            }
            <div class="radar-mini-tools">
                <span class="radar-mini-grip" title={label(t, "radarMiniDrag")} onmousedown={drag}>{ "⠿" }</span>
                <button type="button" disabled={props.data.size <= props.data.min} title={label(t, "radarMiniSmaller")} aria-label={label(t, "radarMiniSmaller")} onclick={step(-20.0)}>{ "−" }</button>
                <button type="button" disabled={props.data.size >= props.data.max} title={label(t, "radarMiniBigger")} aria-label={label(t, "radarMiniBigger")} onclick={step(20.0)}>{ "+" }</button>
                <button type="button" title={close_hint.clone()} aria-label={close_hint.clone()} onclick={close}>{ if props.data.separate { "✕".to_owned() } else { close_hint } }</button>
            </div>
        </>
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct Choice {
    id: String,
    name: String,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Selector {
    label: String,
    title: Option<String>,
    selected: String,
    choices: Vec<Choice>,
}

#[function_component]
pub fn MapPicker(props: &Props<Selector>) -> Html {
    let action = props.action.clone();
    let onchange = Callback::from(move |event: Event| emit(&action, event.target_unchecked_into::<HtmlSelectElement>().value()));
    html! {
        <select class="radar-map" aria-label={props.data.label.clone()} title={props.data.title.clone()} {onchange}>
            {for props.data.choices.iter().map(|choice| html! {
                <option key={choice.id.clone()} value={choice.id.clone()} selected={choice.id == props.data.selected}>{ &choice.name }</option>
            })}
        </select>
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct Chip {
    id: String,
    name: String,
    on: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Chips {
    heading: Option<String>,
    hint: Option<String>,
    floors: bool,
    chips: Vec<Chip>,
}

#[function_component]
pub fn MapChips(props: &Props<Chips>) -> Html {
    let floors = props.data.floors;
    html! {
        <div class={classes!("radar-layers", floors.then_some("radar-floors"))}>
            if let Some(heading) = &props.data.heading {
                <span class="radar-kind" title={props.data.hint.clone()}>{ heading }</span>
            }
            {for props.data.chips.iter().map(|chip| {
                let action = props.action.clone();
                let id = chip.id.clone();
                let click = Callback::from(move |_| emit(&action, &id));
                html! {
                    <button key={chip.id.clone()} type="button" class={classes!("radar-chip", chip.on.then_some("on"))}
                        aria-pressed={chip.on.to_string()} data-chip={(!floors).then(|| chip.id.clone())} onclick={click}>
                        if !floors {
                            <span class={classes!("radar-sw", chip.id.clone())} />{ " " }
                        }
                        { &chip.name }
                    </button>
                }
            })}
        </div>
    }
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Arrows {
    hint: String,
    reset: Option<String>,
    choices: Vec<Choice>,
    focused: HashSet<String>,
}

#[function_component]
pub fn ArrowPicker(props: &Props<Arrows>) -> Html {
    let action = props.action.clone();
    let clear = Callback::from(move |_| emit(&action, None::<String>));
    html! {
        <div class="radar-arrowpick">
            <div class="radar-arrowpick-head">
                <span>{ &props.data.hint }</span>
                if let Some(reset) = &props.data.reset {
                    <button type="button" class="radar-link" onclick={clear}>{ reset }</button>
                }
            </div>
            <div class="radar-arrowpick-list">
                {for props.data.choices.iter().map(|choice| {
                    let checked = props.data.focused.contains(&choice.id);
                    let action = props.action.clone();
                    let id = choice.id.clone();
                    let change = Callback::from(move |_| emit(&action, &id));
                    html! {
                        <label key={choice.id.clone()} class={classes!("radar-arrowpick-opt", checked.then_some("on"))}>
                            <input type="checkbox" {checked} onchange={change} /><span>{ &choice.name }</span>
                        </label>
                    }
                })}
            </div>
        </div>
    }
}
