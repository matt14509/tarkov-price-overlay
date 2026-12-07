use serde::{Deserialize, Serialize};
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
struct Toggle {
    key: String,
    checked: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Row {
    label: String,
    hint: Option<String>,
    control: Toggle,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Section {
    id: String,
    label: String,
    note: Option<String>,
    control: Option<Toggle>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    t: Text,
    font: f64,
    font_options: Vec<i32>,
    opacity: f64,
    background_opacity: f64,
    rows: Vec<Row>,
    order: Vec<Section>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Number { key: &'static str, value: f64 },
    Toggle { key: String, checked: bool },
    Move { id: String, direction: i32 },
}

fn checkbox(props: &Props<Card>, control: &Toggle, name: String) -> Html {
    let callback = props.action.clone();
    let key = control.key.clone();
    let onchange = Callback::from(move |event: Event| emit(&callback, Action::Toggle { key: key.clone(), checked: event.target_unchecked_into::<HtmlInputElement>().checked() }));
    html! { <input type="checkbox" checked={control.checked} aria-label={name} {onchange} /> }
}

fn slider(props: &Props<Card>, key: &'static str, min: &'static str, value: f64) -> Html {
    let callback = props.action.clone();
    let oninput = Callback::from(move |event: InputEvent| {
        if let Ok(value) = event.target_unchecked_into::<HtmlInputElement>().value().parse() {
            emit(&callback, Action::Number { key, value });
        }
    });
    html! { <input type="range" {min} max="100" step="1" value={value.to_string()} {oninput} class="opacity-slider" /> }
}

fn order_button(props: &Props<Card>, section: &Section, direction: i32, disabled: bool) -> Html {
    let action = props.action.clone();
    let id = section.id.clone();
    let click = Callback::from(move |_| emit(&action, Action::Move { id: id.clone(), direction }));
    let (symbol, key) = if direction < 0 { ("▲", "moveUp") } else { ("▼", "moveDown") };
    html! { <button type="button" {disabled} title={label(&props.data.t, key)} onclick={click}>{ symbol }</button> }
}

#[function_component]
pub fn DisplaySettings(props: &Props<Card>) -> Html {
    let editing = use_state(|| false);
    let opacity_field = use_node_ref();
    {
        let opacity_field = opacity_field.clone();
        use_effect_with(*editing, move |editing| {
            if *editing {
                if let Some(input) = opacity_field.cast::<HtmlInputElement>() {
                    let _ = input.focus();
                }
            }
        });
    }
    let card = &props.data;
    let t = &card.t;
    let font = {
        let callback = props.action.clone();
        Callback::from(move |event: Event| {
            if let Ok(value) = event.target_unchecked_into::<HtmlSelectElement>().value().parse() {
                emit(&callback, Action::Number { key: "fontSize", value });
            }
        })
    };
    let opacity_input = {
        let callback = props.action.clone();
        Callback::from(move |event: InputEvent| {
            if let Ok(value) = event.target_unchecked_into::<HtmlInputElement>().value().parse() {
                emit(&callback, Action::Number { key: "opacity", value });
            }
        })
    };
    let commit = {
        let callback = props.action.clone();
        let editing = editing.clone();
        let fallback = card.opacity;
        Callback::from(move |event: FocusEvent| {
            let value = event.target_unchecked_into::<HtmlInputElement>().value_as_number();
            let value = if value.is_finite() { value } else { fallback };
            let opacity = if value == 0.0 { 100.0 } else { value.clamp(20.0, 100.0) };
            emit(&callback, Action::Number { key: "opacity", value: opacity });
            editing.set(false);
        })
    };
    let begin = {
        let editing = editing.clone();
        Callback::from(move |_| editing.set(true))
    };
    let finish_key = Callback::from(move |event: KeyboardEvent| {
        if matches!(event.key().as_str(), "Enter" | "Escape") {
            let _ = event.target_unchecked_into::<HtmlInputElement>().blur();
        }
    });
    html! {
        <>
            <div class="settings-section-header">{ label(t, "displaySection") }</div>
            <div class="settings-row">
                <label>{ label(t, "fontSize") }</label>
                <select onchange={font} aria-label={label(t, "fontSize")} class="font-size-select">
                    {for card.font_options.iter().map(|size| html! {
                        <option key={size.to_string()} value={size.to_string()} selected={f64::from(*size) == card.font}>{ format!("{size}px") }</option>
                    })}
                </select>
            </div>
            <div class="settings-row op-row">
                <label title={label(t, "opacityHint")}>{ label(t, "opacity") }</label>
                <div class="opacity-row">
                    { slider(props, "opacity", "20", card.opacity) }
                    if *editing {
                        <input type="number" min="20" max="100" value={card.opacity.to_string()} ref={opacity_field} oninput={opacity_input}
                            onblur={commit} onkeydown={finish_key} class="opacity-number" />
                    } else {
                        <span class="opacity-readout" title={label(t, "opacityClickHint")} onclick={begin}>{ format!("{}%", card.opacity) }</span>
                    }
                </div>
            </div>
            <div class="settings-row op-row">
                <label title={label(t, "bgOpacityHint")}>{ label(t, "bgOpacity") }</label>
                <div class="opacity-row">
                    { slider(props, "bgOpacity", "0", card.background_opacity) }
                    <span class="opacity-readout">{ format!("{}%", card.background_opacity) }</span>
                </div>
            </div>
            {for card.rows.iter().map(|row| html! {
                <div key={row.control.key.clone()} class="settings-row">
                    <label title={row.hint.clone()}>{ &row.label }</label>
                    { checkbox(props, &row.control, row.label.clone()) }
                </div>
            })}
            <div class="settings-row settings-row-stack">
                <label title={label(t, "displayOrderHint")}>{ label(t, "displayOrderSection") }</label>
                <div class="settings-hint">{ label(t, "displayOrderHint") }</div>
                {for card.order.iter().enumerate().map(|(index, section)| html! {
                    <div key={section.id.clone()} class="order-row">
                        if let Some(control) = &section.control {
                            { checkbox(props, control, section.label.clone()) }
                        } else {
                            <span class="order-nocheck" aria-hidden="true" />
                        }
                        <span class="order-label" title={section.note.clone()}>
                            { &section.label }
                            if let Some(note) = &section.note {
                                <span class="settings-hint-inline">{ " · " }{ note }</span>
                            }
                        </span>
                        { order_button(props, section, -1, index == 0) }
                        { order_button(props, section, 1, index + 1 == card.order.len()) }
                    </div>
                })}
            </div>
        </>
    }
}
