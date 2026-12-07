use serde::Deserialize;
use web_sys::HtmlInputElement;
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
pub struct Share {
    t: Text,
    on: bool,
    closed: bool,
}

#[function_component]
pub fn MapShare(props: &Props<Share>) -> Html {
    let on_action = props.action.clone();
    let onchange = Callback::from(move |event: Event| emit(&on_action, event.target_unchecked_into::<HtmlInputElement>().checked()));
    let t = &props.data.t;
    html! {
        <div class={classes!("settings-row", props.data.closed.then_some("mapshare-closed"))}>
            <label>
                { label(t, "mapShareOn") }
                if props.data.closed {
                    <span class="mapshare-closed-note">{ " · " }{ label(t, "mapShareClosed") }</span>
                }
            </label>
            <input type="checkbox" checked={props.data.on} aria-label={label(t, "mapShareOn")} {onchange} />
        </div>
    }
}

#[function_component]
pub fn SafetyNote(props: &Props<Text>) -> Html {
    let t = &props.data;
    html! {
        <div class="safety-note">
            <div><b>{ label(t, "safetyReads") }</b>{ " " }{ label(t, "safetyReadsList") }</div>
            <div><b>{ label(t, "safetyNever") }</b>{ " " }{ label(t, "safetyNeverList") }</div>
            <div class="dim">{ label(t, "safetyCaveat") }</div>
        </div>
    }
}
