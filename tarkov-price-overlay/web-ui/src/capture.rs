use serde::{Deserialize, Serialize};
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::panels::{emit, icon, label, Props, Text};

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Field {
    OffsetX,
    OffsetY,
    Width,
    Height,
    GroundOffsetX,
    GroundOffsetY,
    GroundWidth,
    GroundHeight,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Slider {
    key: Field,
    label: String,
    min: f64,
    max: f64,
    value: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Capture {
    t: Text,
    anchor: Anchor,
    primary: Vec<Slider>,
    ground: Vec<Slider>,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Anchor {
    Center,
    Cursor,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Close,
    Anchor { value: Anchor },
    Region { key: Field, value: f64 },
    ResetPrimary,
    ResetGround,
    AutoScale,
}

#[derive(Properties, Clone, PartialEq)]
struct SliderProps {
    field: Slider,
    edit_hint: String,
    editing: bool,
    edit: Callback<Option<Field>>,
    change: Callback<(Field, f64)>,
}

#[function_component]
fn CaptureSlider(props: &SliderProps) -> Html {
    let input = use_node_ref();
    {
        let input = input.clone();
        use_effect_with(props.editing, move |editing| {
            if *editing {
                if let Some(input) = input.cast::<HtmlInputElement>() {
                    let _ = input.focus();
                }
            }
        });
    }
    let key = props.field.key;
    let oninput = {
        let change = props.change.clone();
        Callback::from(move |event: InputEvent| {
            let value = event.target_unchecked_into::<HtmlInputElement>().value_as_number();
            if value.is_finite() {
                change.emit((key, value.trunc()));
            }
        })
    };
    let onblur = {
        let change = props.change.clone();
        let edit = props.edit.clone();
        let (min, max, fallback) = (props.field.min, props.field.max, props.field.value);
        Callback::from(move |event: FocusEvent| {
            let value = event.target_unchecked_into::<HtmlInputElement>().value_as_number();
            let value = if value.is_finite() { value.trunc() } else { fallback };
            change.emit((key, min.max(max.min(value))));
            edit.emit(None);
        })
    };
    let onkeydown = Callback::from(move |event: KeyboardEvent| {
        if matches!(event.key().as_str(), "Enter" | "Escape") {
            let _ = event.target_unchecked_into::<HtmlInputElement>().blur();
        }
    });
    let open = {
        let edit = props.edit.clone();
        Callback::from(move |_| edit.emit(Some(key)))
    };
    html! {
        <div class="settings-row">
            <label>{ &props.field.label }</label>
            <div class="opacity-row">
                <input type="range" min={props.field.min.to_string()} max={props.field.max.to_string()} step="1"
                    value={props.field.value.to_string()} class="opacity-slider" aria-label={props.field.label.clone()} oninput={oninput.clone()} />
                if props.editing {
                    <input type="number" value={props.field.value.to_string()} class="opacity-number" aria-label={props.field.label.clone()}
                        ref={input} {oninput} {onblur} {onkeydown} />
                } else {
                    <span class="opacity-readout" title={props.edit_hint.clone()} onclick={open}>{ props.field.value }</span>
                }
            </div>
        </div>
    }
}

#[function_component]
pub fn CaptureDialog(props: &Props<Capture>) -> Html {
    let editing = use_state(|| None::<Field>);
    let t = &props.data.t;
    let set_anchor = {
        let callback = props.action.clone();
        Callback::from(move |event: Event| {
            let anchor = if event.target_unchecked_into::<HtmlSelectElement>().value() == "cursor" { Anchor::Cursor } else { Anchor::Center };
            emit(&callback, Action::Anchor { value: anchor });
        })
    };
    let edit = {
        let editing = editing.clone();
        Callback::from(move |field| editing.set(field))
    };
    let change = {
        let callback = props.action.clone();
        Callback::from(move |(key, value)| emit(&callback, Action::Region { key, value }))
    };
    let button = |action: fn() -> Action| {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, action()))
    };
    let sliders = |fields: &[Slider]| -> Html {
        fields.iter().enumerate().map(|(index, field)| html! {
            <CaptureSlider key={index} field={field.clone()} edit_hint={label(t, "opacityClickHint")} editing={*editing == Some(field.key)} edit={edit.clone()} change={change.clone()} />
        }).collect()
    };
    html! {
        <div class="capture-modal-backdrop">
            <div class="capture-modal" role="dialog" aria-labelledby="capture-modal-title">
                <div class="capture-modal-header">
                    <span id="capture-modal-title" class="capture-modal-title">
                        { icon("M4 1.5v10.5h10.5M1.5 4h10.5v10.5") }{ " " }{ label(t, "captureRegionTitle") }
                    </span>
                    <button class="settings-btn" type="button" title={label(t, "captureRegionCloseHint")} onclick={button(|| Action::Close)}>
                        { icon("M4 4l8 8M12 4l-8 8") }
                    </button>
                </div>
                <div class="capture-modal-body">
                    <div class="settings-row" title={label(t, "previewAnchorHint")}>
                        <label>{ label(t, "previewAnchor") }</label>
                        <select aria-label={label(t, "previewAnchor")} onchange={set_anchor}>
                            <option value="center" selected={props.data.anchor == Anchor::Center}>{ label(t, "previewAnchorCenter") }</option>
                            <option value="cursor" selected={props.data.anchor == Anchor::Cursor}>{ label(t, "previewAnchorCursor") }</option>
                        </select>
                    </div>
                    <div class="capture-legend">
                        {for [("#00e5ff", "legendAnchor"), ("#ff4040", "legendPrimary"), ("#ffc040", "legendGround")].into_iter().map(|(color, key)| html! {
                            <div key={key} class="capture-legend-row">
                                <span class="legend-swatch" style={format!("background: {color}")} aria-hidden="true" />
                                <span>{ label(t, key) }</span>
                            </div>
                        })}
                        <div class="capture-legend-note">{ label(t, if props.data.anchor == Anchor::Center { "legendNoteCenter" } else { "legendNoteCursor" }) }</div>
                    </div>
                    <div class="capture-modal-section-title">{ label(t, "captureRegion") }</div>
                    { sliders(&props.data.primary) }
                    <div class="settings-hint">{ label(t, "captureHint") }</div>
                    <div class="capture-modal-actions">
                        <button class="reset-btn" type="button" onclick={button(|| Action::ResetPrimary)}>{ label(t, "reset") }</button>
                        <button class="reset-btn" type="button" title={label(t, "autoScaleHint")} onclick={button(|| Action::AutoScale)}>{ label(t, "autoScaleToMonitor") }</button>
                    </div>
                    <div class="capture-modal-section-title">{ label(t, "groundCaptureRegion") }</div>
                    { sliders(&props.data.ground) }
                    <div class="settings-hint">{ label(t, "groundCaptureHint") }</div>
                    <div class="capture-modal-actions">
                        <button class="reset-btn" type="button" onclick={button(|| Action::ResetGround)}>{ label(t, "reset") }</button>
                    </div>
                    <div class="capture-modal-footer">
                        <button class="reset-btn" type="button" onclick={button(|| Action::Close)}>{ label(t, "captureRegionDone") }</button>
                    </div>
                </div>
            </div>
        </div>
    }
}
