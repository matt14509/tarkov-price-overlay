use serde::{Deserialize, Serialize};
use yew::prelude::*;

use crate::map_scene::Position;
use crate::panels::{emit, icon, label, Props, Text};
use crate::screenshot::shot_button;
use crate::shot_state::{shot_view, Status};

#[derive(Clone, PartialEq, Deserialize)]
struct MapAge {
    text: String,
    stale: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct DocumentsToggle {
    active: bool,
    label: String,
    hint: String,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Toolbar {
    t: Text,
    hold: bool,
    center: bool,
    rotate: bool,
    close: bool,
    scale: Option<f64>,
    age: Option<MapAge>,
    shot: Option<Status>,
    documents: Option<DocumentsToggle>,
    credit: Option<String>,
    floor: Option<String>,
    raid_left: Option<f64>,
    hide_bottom: Option<bool>,
    hide_side: Option<bool>,
}

#[function_component]
pub fn MapToolbar(props: &Props<Toolbar>) -> Html {
    let t = &props.data.t;
    let click = |name: &'static str| {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, name))
    };
    let stop_double_click = Callback::from(|event: MouseEvent| event.stop_propagation());
    let stop_pointer_down = Callback::from(|event: PointerEvent| event.stop_propagation());
    html! {
        <>
            <div class="radar-maptools">
                if let Some(documents) = &props.data.documents {
                    <button type="button" class={classes!("radar-document-toggle", documents.active.then_some("on"))}
                        aria-pressed={documents.active.to_string()} title={documents.hint.clone()} aria-label={documents.hint.clone()}
                        onclick={click("documents")} onpointerdown={stop_pointer_down.clone()}
                        ondblclick={stop_double_click.clone()} data-tool="bp-document-spawns">
                        { icon("M4 2.5h5.5l3 3V13.5H4zM9.5 2.5v3h3M6 8h4.5M6 10.5h4.5") }
                        { &documents.label }
                    </button>
                }
                if let Some(shot) = &props.data.shot {
                    { shot_button(&shot_view(Some(shot), t), click("shot"), Some("auto-shot-compact")) }
                }
                if let Some(age) = &props.data.age {
                    <span class={classes!("radar-age", age.stale.then_some("stale"))}>{ &age.text }</span>
                }
                <button type="button" class={props.data.hold.then_some("on")} aria-pressed={props.data.hold.to_string()} onclick={click("hold")}
                    ondblclick={stop_double_click.clone()} title={label(t, if props.data.hold { "radarMapHoldOn" } else { "radarMapHoldOff" })} aria-label={label(t, "radarMapHold")}>
                    <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true">
                        <rect x="3" y="7" width="10" height="7" rx="1.5" /> <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
                    </svg>
                </button>
                if props.data.center {
                    <button type="button" onclick={click("center")} title={label(t, "radarMapMe")}>
                        <svg class="ui-icon" viewBox="0 0 16 16" aria-hidden="true">
                            <circle cx="8" cy="8" r="5" /> <path d="M8 1v2.5M8 12.5V15M1 8h2.5M12.5 8H15" />
                        </svg>
                        { " " }{ label(t, "radarMapMe") }
                    </button>
                }
                <button type="button" onclick={click("fit")} title={label(t, "radarMapFit")}>{ label(t, "radarMapFit") }</button>
                if props.data.rotate {
                    <button type="button" onclick={click("rotate")} title={label(t, "radarMapRotate")} aria-label={label(t, "radarMapRotate")}>
                        { icon("M13 8a5 5 0 1 1-1.5-3.5M13.5 2.5v3h-3") }
                    </button>
                }
                if props.data.close {
                    <button type="button" class="radar-map-close" onclick={click("close")} ondblclick={stop_double_click.clone()}
                        title={label(t, "radarClose")} aria-label={label(t, "radarClose")}>{ icon("M9 3 4 8l5 5M4 8h10") }</button>
                }
            </div>
            if let Some(scale) = props.data.scale {
                <div class="radar-mapscale">
                    { format!("━ {}m", [10, 25, 50, 100, 200, 500].into_iter().find(|&m| f64::from(m) * scale >= 40.0).unwrap_or(1000)) }
                </div>
            }
            if !props.data.rotate {
                <div class="radar-mapup">{ "▲ " }{ label(t, "radarMapHeadingUp") }</div>
            }
            if let Some(credit) = &props.data.credit {
                <div class="radar-mapcredit">{ credit }</div>
            }
            if let Some(seconds) = props.data.raid_left {
                <div class="radar-raidleft" title={label(t, "radarRaidLeftHint")}>{ format!("⏱ {}{}", (seconds / 60.0).round().max(1.0), label(t, "radarMinShort")) }</div>
            }
            if let Some(floor) = &props.data.floor {
                <div class="radar-mapfloor">{ floor }</div>
            }
            if let Some(hidden) = props.data.hide_bottom {
                <button type="button" class="radar-edge-btn bottom" data-tool="toggle-bottom" onclick={click("bottom")} onpointerdown={stop_pointer_down.clone()}
                    ondblclick={stop_double_click.clone()} title={label(t, if hidden { "radarExpandBottom" } else { "radarCollapseBottom" })}
                    aria-label={label(t, if hidden { "radarExpandBottom" } else { "radarCollapseBottom" })}>{ if hidden { "▴" } else { "▾" } }</button>
            }
            if let Some(hidden) = props.data.hide_side {
                <button type="button" class="radar-edge-btn right" data-tool="toggle-side" onclick={click("side")} onpointerdown={stop_pointer_down}
                    ondblclick={stop_double_click} title={label(t, if hidden { "radarExpandSide" } else { "radarCollapseSide" })}
                    aria-label={label(t, if hidden { "radarExpandSide" } else { "radarCollapseSide" })}>{ if hidden { "‹" } else { "›" } }</button>
            }
        </>
    }
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    t: Text,
    floating: bool,
    name: String,
    english: Option<String>,
    position: Position,
    player: Option<Position>,
    #[serde(default)]
    flat: bool,
    switches: Vec<String>,
    remove_label: Option<usize>,
    arrow: Option<Arrow>,
    key: Option<Key>,
    add_stop: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Arrow {
    id: String,
    focused: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Key {
    id: String,
    owned: bool,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SelectionAction {
    RemoveLabel { index: usize },
    Arrow { id: String },
    Key { id: String },
    AddStop { p: Position, name: String },
}

#[function_component]
pub fn MapSelection(props: &Props<Selection>) -> Html {
    let t = &props.data.t;
    let click = |event: SelectionAction| {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, &event))
    };
    html! {
        <div class={classes!("radar-mapsel", props.data.floating.then_some("floating"))}>
            <b>{ &props.data.name }</b>
            if let Some(english) = props.data.english.as_ref().filter(|name| !name.is_empty()) {
                <span>{ format!(" ({english})") }</span>
            }
            if !props.data.switches.is_empty() {
                {{
                    let chain = props.data.switches.iter().enumerate().map(|(index, name)| {
                        if props.data.switches.len() > 1 { format!("{} {name}", index + 1) } else { name.clone() }
                    }).collect::<Vec<_>>().join(" → ");
                    format!(" · ⚡ {chain}")
                }}
            }
            if let Some([x, y, z]) = props.data.player {
                { format!(" · {}m", (props.data.position[0] - x).hypot(props.data.position[2] - z).round()) }
                if !props.data.flat {
                    {{
                        let height = props.data.position[1] - y;
                        if height.abs() >= 2.5 {
                            format!(" · {}{}m", if height > 0.0 { "▲" } else { "▼" }, height.abs().round())
                        } else {
                            String::new()
                        }
                    }}
                }
            }
            if let Some(index) = props.data.remove_label {
                <button type="button" class="radar-planadd" onclick={click(SelectionAction::RemoveLabel { index })}>{ label(t, "radarLabelDel") }</button>
            }
            if let Some(arrow) = &props.data.arrow {
                <button type="button" class="radar-planadd" onclick={click(SelectionAction::Arrow { id: arrow.id.clone() })}>
                    { "➤ " }{ label(t, if arrow.focused { "radarArrowReset" } else { "radarArrowPinOn" }) }
                </button>
            }
            if let Some(key) = &props.data.key {
                <button type="button" class="radar-planadd" onclick={click(SelectionAction::Key { id: key.id.clone() })}>
                    { label(t, if key.owned { "radarMyKeyOff" } else { "radarMyKeyOn" }) }
                </button>
            }
            if props.data.add_stop {
                <button type="button" class="radar-planadd" onclick={click(SelectionAction::AddStop { p: props.data.position, name: props.data.name.split(" · ").take(2).collect::<Vec<_>>().join(" · ") })}>
                    { "＋ " }{ label(t, "radarPlanAdd") }
                </button>
            }
        </div>
    }
}
