use serde::Deserialize;
use yew::prelude::*;

use crate::panels::{emit, icon, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
pub struct TourData {
    t: Text,
    step: Option<Step>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Step {
    index: usize,
    count: usize,
    title: String,
    body: String,
    arrow: Option<bool>,
}

#[function_component]
pub fn Tour(props: &Props<TourData>) -> Html {
    let t = &props.data.t;
    let button = |action: &'static str| {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, action))
    };
    if let Some(step) = &props.data.step {
        let last = step.index + 1 == step.count;
        let next_label = if step.index == 0 { "tourStart" } else if last { "tourFinish" } else { "tourNext" };
        html! {
            <div class="tour" role="dialog" aria-live="polite">
                <div class="tour-top">
                    <span class="tour-count">{ format!("{} / {}", step.index + 1, step.count) }</span>
                    <button class="tour-skip" type="button" onclick={button("skip")}>{ label(t, "tourSkip") }</button>
                </div>
                if let Some(open) = step.arrow {
                    <div class="tour-arrow">{ if open { "▼ " } else { "▲ " } }{ label(t, if open { "tourLookBelow" } else { "tourLook" }) }</div>
                }
                <div class="tour-title">{ &step.title }</div>
                <div class="tour-body">{ &step.body }</div>
                <div class="tour-actions">
                    if step.index > 0 {
                        <button class="reset-btn" type="button" onclick={button("previous")}>{ label(t, "tourPrev") }</button>
                    }
                    if last {
                        <button class="reset-btn tour-manual" type="button" onclick={button("manual")}>
                            { icon("M2.5 2.5h4A1.5 1.5 0 0 1 8 4v9.5a1.5 1.5 0 0 0-1.5-1.5h-4zM13.5 2.5h-4A1.5 1.5 0 0 0 8 4v9.5a1.5 1.5 0 0 1 1.5-1.5h4z") }{ " " }{ label(t, "startManual") }
                        </button>
                    }
                    <button class="reset-btn tour-next" type="button" onclick={button(if last { "finish" } else { "next" })}>{ label(t, next_label) }</button>
                </div>
            </div>
        }
    } else {
        html! {
            <div class="tour tour-resume" role="status">
                <div class="tour-title">{ label(t, "tourResumeTitle") }</div>
                <div class="tour-body">{ label(t, "tourResumeBody") }</div>
                <div class="tour-actions">
                    <button class="reset-btn" type="button" onclick={button("dismiss")}>{ label(t, "tourResumeNo") }</button>
                    <button class="reset-btn tour-next" type="button" onclick={button("resume")}>{ label(t, "tourResumeYes") }</button>
                </div>
            </div>
        }
    }
}
