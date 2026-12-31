use serde::{Deserialize, Serialize};
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::{HtmlElement, Node};
use yew::prelude::*;

use crate::map_loot_controls::{layer_menu, Layers};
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
    layers: Option<Layers>,
    #[serde(default)]
    reference: bool,
    credit: Option<String>,
    floor: Option<String>,
    raid_left: Option<f64>,
    #[serde(default)]
    raid_exact: bool,
    hide_bottom: Option<bool>,
    hide_side: Option<bool>,
}

#[function_component]
pub fn MapToolbar(props: &Props<Toolbar>) -> Html {
    let t = &props.data.t;
    let open = use_state(|| false);
    let layer_button = use_node_ref();
    let layer_panel = use_node_ref();
    {
        let open = open.clone();
        let layer_button = layer_button.clone();
        let layer_panel = layer_panel.clone();
        use_effect_with(*open && props.data.layers.is_some(), move |visible| {
            let listener = visible.then(|| {
                let document = web_sys::window()?.document()?;
                if let Some(panel) = layer_panel.cast::<HtmlElement>() {
                    let _ = panel.focus();
                }
                let listener = Closure::<dyn FnMut(PointerEvent)>::new(move |event: PointerEvent| {
                    let Some(target) = event.target().and_then(|target| target.dyn_into::<Node>().ok()) else { return };
                    let inside = [&layer_button, &layer_panel].into_iter()
                        .any(|reference| reference.cast::<Node>().is_some_and(|el| el.contains(Some(&target))));
                    if !inside { open.set(false); }
                });
                document.add_event_listener_with_callback("pointerdown", listener.as_ref().unchecked_ref()).ok()?;
                Some((document, listener))
            }).flatten();
            move || {
                if let Some((document, listener)) = listener {
                    let _ = document.remove_event_listener_with_callback("pointerdown", listener.as_ref().unchecked_ref());
                }
            }
        });
    }
    let toggle_layers = {
        let open = open.clone();
        Callback::from(move |_| open.set(!*open))
    };
    let close_layers = {
        let open = open.clone();
        let layer_button = layer_button.clone();
        Callback::from(move |event: KeyboardEvent| {
            if *open && event.key() == "Escape" {
                event.stop_propagation();
                open.set(false);
                if let Some(button) = layer_button.cast::<HtmlElement>() { let _ = button.focus(); }
            }
        })
    };
    let click = |name: &'static str| {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, name))
    };
    let stop_double_click = Callback::from(|event: MouseEvent| event.stop_propagation());
    let stop_pointer_down = Callback::from(|event: PointerEvent| event.stop_propagation());
    html! {
        <>
            <div class="radar-maptools">
                if props.data.layers.is_some() {
                    <button type="button" ref={layer_button} class={classes!("radar-layer-button", (*open).then_some("on"))}
                        aria-expanded={open.to_string()} onclick={toggle_layers} onkeydown={close_layers.clone()}
                        onpointerdown={stop_pointer_down.clone()} ondblclick={stop_double_click.clone()} data-tool="map-layers">
                        { icon("M8 2 14 5.5 8 9 2 5.5ZM2 8.5 8 12 14 8.5M2 11.5 8 15 14 11.5") }
                        { label(t, "radarMapLayers") }
                    </button>
                }
                if props.data.reference {
                    <button type="button" title={label(t, "refTitle")} aria-label={label(t, "refTitle")} data-tool="map-reference"
                        onclick={click("reference")} onpointerdown={stop_pointer_down.clone()} ondblclick={stop_double_click.clone()}>
                        { icon("M2.5 2.5h4A1.5 1.5 0 0 1 8 4v9.5a1.5 1.5 0 0 0-1.5-1.5h-4zM13.5 2.5h-4A1.5 1.5 0 0 0 8 4v9.5a1.5 1.5 0 0 1 1.5-1.5h4z") }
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
            if let Some(layers) = props.data.layers.as_ref().filter(|_| *open) {
                <section ref={layer_panel} class="radar-layer-panel" tabindex="-1" aria-label={label(t, "radarMapLayers")}
                    onkeydown={close_layers} onpointerdown={stop_pointer_down.clone()} ondblclick={stop_double_click.clone()}>
                    { layer_menu(layers, t, &props.action) }
                </section>
            }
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
                <div class={classes!("radar-raidleft", (seconds < 600.0).then_some("urgent"))} title={label(t, "radarRaidLeftHint")}>{ format!("{}{:02}:{:02}", if props.data.raid_exact { "" } else { "~" }, seconds as u64 / 60, seconds as u64 % 60) }</div>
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
    detail: Option<String>,
    position: Position,
    player: Option<Position>,
    #[serde(default)]
    flat: bool,
    switches: Vec<String>,
    remove_label: Option<usize>,
    arrow: Option<Arrow>,
    key: Option<Key>,
    add_stop: bool,
    reference_quest: Option<String>,
    loot_access: Option<LootAccess>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct LootAccess {
    floor: Option<String>,
    other_floor: bool,
    required_key: Option<LootKey>,
    doors: Vec<LootDoor>,
    #[serde(default)]
    show_unknown: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct LootKey {
    id: String,
    name: String,
    link: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct LootDoor {
    name: Option<String>,
    distance: u32,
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
    Reference { id: String },
    LootFloor,
    LootDoor { index: usize },
    LootKey { id: String },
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
            if let Some(detail) = props.data.detail.as_ref().filter(|detail| !detail.is_empty()) {
                <div class="radar-map-rule">{ detail }</div>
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
            if let Some(id) = &props.data.reference_quest {
                <button type="button" class="radar-link" onclick={click(SelectionAction::Reference { id: id.clone() })}>{ label(t, "refTitle") }</button>
            }
            if let Some(access) = &props.data.loot_access {
                <div class="radar-loot-access">
                    <div class="radar-loot-floor-row">
                        <span>{ access.floor.clone().unwrap_or_else(|| label(t, "radarLootFloorUnknown")) }</span>
                        if access.other_floor {
                            <button type="button" class="radar-link" onclick={click(SelectionAction::LootFloor)}>{ label(t, "radarLootShowFloor") }</button>
                        }
                    </div>
                    if let Some(key) = &access.required_key {
                        <div>
                            { label(t, "radarLootKeyNeeded") }{ " · " }
                            if key.link {
                                <button type="button" class="radar-link" onclick={click(SelectionAction::LootKey { id: key.id.clone() })}>{ &key.name }</button>
                            } else {
                                { &key.name }
                            }
                        </div>
                    } else if !access.doors.is_empty() {
                        <div>{ label(t, "radarLootDoorsNear") }</div>
                        <ul>
                        {for access.doors.iter().enumerate().map(|(index, door)| html! {
                            <li>
                                <button type="button" class="radar-link" onclick={click(SelectionAction::LootDoor { index })} title={label(t, "radarLootShowDoor")}>
                                    { door.name.clone().unwrap_or_else(|| label(t, "radarLootDoorKeyUnknown")) }
                                </button>
                                <span>{ " · " }{ label(t, "radarLootDoorDistance").replace("{n}", &door.distance.to_string()) }</span>
                            </li>
                        })}
                        </ul>
                        <div class="radar-loot-access-note">{ label(t, "radarLootDoorUnconfirmed") }</div>
                    } else if access.show_unknown {
                        <div class="radar-loot-access-note">{ label(t, "radarLootAccessUnknown") }</div>
                    }
                </div>
            }
        </div>
    }
}
