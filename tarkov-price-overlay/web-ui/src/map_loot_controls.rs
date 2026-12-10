use js_sys::Function;
use serde::{Deserialize, Serialize};
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Controls {
    t: Text,
    search: Search,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layers {
    spawns: Vec<MapLayer>,
    navigation: Vec<MapLayer>,
    loot: Option<Filters>,
    side: Option<String>,
    side_hint: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct MapLayer {
    id: String,
    name: String,
    on: bool,
    hint: Option<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Filters {
    rich: Option<Chip>,
    loose: Option<LooseFilter>,
    regular: Vec<Chip>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Chip {
    id: String,
    label: String,
    count: usize,
    active: bool,
    icon: Option<String>,
    color: String,
    title: Option<String>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct NumberOption {
    value: f64,
    label: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct LooseFilter {
    chip: Chip,
    minimum: f64,
    options: Vec<NumberOption>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    open: bool,
    query: String,
    has_selection: bool,
    hide_caches: bool,
    minimum_chance: f64,
    chance_options: Vec<NumberOption>,
    picks: Vec<Pick>,
    results: Vec<SearchResult>,
    summary: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Pick {
    id: String,
    name: String,
    icon: Option<String>,
    hint: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct SearchResult {
    id: String,
    name: String,
    icon: Option<String>,
    active: bool,
    meta: String,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    ToggleMapLayer { id: String },
    ToggleLayer { id: String },
    MinimumPrice { value: f64 },
    Query { value: String },
    CloseSearch,
    TogglePick { id: String },
    ClearPicks,
    ToggleCaches,
    MinimumChance { value: f64 },
}

fn click(action: &Function, event: Action) -> Callback<MouseEvent> {
    let action = action.clone();
    Callback::from(move |_| emit(&action, event.clone()))
}

fn select_number(action: &Function, event: fn(f64) -> Action) -> Callback<Event> {
    let action = action.clone();
    Callback::from(move |change: Event| {
        if let Ok(value) = change.target_unchecked_into::<HtmlSelectElement>().value().parse() {
            emit(&action, event(value));
        }
    })
}

fn options(choices: &[NumberOption], current: f64) -> Html {
    html! {
        {for choices.iter().map(|choice| html! {
            <option key={choice.value.to_string()} value={choice.value.to_string()} selected={choice.value == current}>
                { &choice.label }
            </option>
        })}
    }
}

fn toggle(action: &Function, event: Action) -> Callback<Event> {
    let action = action.clone();
    Callback::from(move |_| emit(&action, event.clone()))
}

fn loot_layer(chip: &Chip, action: &Function) -> Html {
    let onchange = toggle(action, Action::ToggleLayer { id: chip.id.clone() });
    html! {
        <label key={chip.id.clone()} class="radar-layer-choice" title={chip.title.clone()} data-chip={format!("loot-{}", chip.id)}>
            <input type="checkbox" checked={chip.active} {onchange} />
            if chip.id == "loose" {
                <svg class="radar-lootbadge" width="11" height="11" viewBox="0 0 12 12" aria-hidden="true">
                    <rect x="3" y="3" width="6" height="6" rx="1.1" transform="rotate(45 6 6)" fill={chip.color.clone()} stroke="#fff3bf" stroke-width="0.9" />
                </svg>
            } else {
                <svg class="radar-lootbadge" width="14" height="14" viewBox="0 0 24 24" aria-hidden="true">
                    <rect width="24" height="24" rx="6" fill={chip.color.clone()} />
                    <path d={chip.icon.clone()} transform="translate(3 3) scale(0.75)" fill="#11151b" fill-rule="evenodd" />
                </svg>
            }
            <span>{ &chip.label }</span>
            <span class="radar-layer-count">{ chip.count }</span>
        </label>
    }
}

fn loot_layers(filters: &Filters, t: &Text, action: &Function) -> Html {
    let price_hint = label(t, "radarLootRichPriceHint");
    html! {
        <fieldset class="radar-layer-group">
            <legend>{ label(t, "radarMapLayerLoot") }</legend>
            <div class="radar-layer-grid">
                if let Some(loose) = &filters.loose {
                    <div class="radar-layer-price">
                        { loot_layer(&loose.chip, action) }
                        <select class={classes!("radar-rich-price", loose.chip.active.then_some("on"))}
                            title={price_hint.clone()} aria-label={price_hint} data-tool="loot-rich-price"
                            onchange={select_number(action, |value| Action::MinimumPrice { value })}>
                            { options(&loose.options, loose.minimum) }
                        </select>
                    </div>
                }
                if let Some(rich) = &filters.rich {
                    { loot_layer(rich, action) }
                }
                {for filters.regular.iter().map(|chip| loot_layer(chip, action))}
            </div>
        </fieldset>
    }
}

fn map_layers(title: String, layers: &[MapLayer], action: &Function) -> Html {
    html! {
        <fieldset class="radar-layer-group">
            <legend>{ title }</legend>
            <div class="radar-layer-grid">
                {for layers.iter().map(|layer| {
                    let onchange = toggle(action, Action::ToggleMapLayer { id: layer.id.clone() });
                    html! {
                        <label key={layer.id.clone()} class="radar-layer-choice" title={layer.hint.clone()} data-chip={layer.id.clone()}>
                            <input type="checkbox" checked={layer.on} {onchange} />
                            <span class={classes!("radar-sw", layer.id.clone())} aria-hidden="true" />
                            <span>{ &layer.name }</span>
                        </label>
                    }
                })}
            </div>
        </fieldset>
    }
}

pub fn layer_menu(layers: &Layers, t: &Text, action: &Function) -> Html {
    html! {
        <>
            if let Some(side) = &layers.side {
                <div class="radar-layer-side" title={layers.side_hint.clone()}>{ side }</div>
            }
            { map_layers(label(t, "radarMapLayerSpawns"), &layers.spawns, action) }
            if let Some(filters) = &layers.loot {
                { loot_layers(filters, t, action) }
            }
            { map_layers(label(t, "radarMapLayerNavigation"), &layers.navigation, action) }
        </>
    }
}

fn item_icon(icon: &Option<String>) -> Html {
    icon.as_ref().filter(|src| !src.is_empty()).map_or_else(Html::default, |src| html! {
        <img src={src.clone()} alt="" />
    })
}

fn search_panel(search: &Search, t: &Text, action: &Function, input: NodeRef) -> Html {
    let oninput = {
        let action = action.clone();
        Callback::from(move |event: InputEvent| {
            emit(&action, Action::Query { value: event.target_unchecked_into::<HtmlInputElement>().value() });
        })
    };
    let onkeydown = {
        let action = action.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Escape" {
                emit(&action, Action::CloseSearch);
            }
        })
    };
    let chance_hint = label(t, "radarLootMinPctHint");
    let filters = html! {
        <>
            <select class={classes!("radar-findloot-minpct", (search.minimum_chance > 0.0).then_some("on"))}
                title={chance_hint.clone()} aria-label={chance_hint}
                onchange={select_number(action, |value| Action::MinimumChance { value })}>
                { options(&search.chance_options, search.minimum_chance) }
            </select>
            <button type="button" class={classes!("radar-findloot-caches", search.hide_caches.then_some("on"))}
                aria-pressed={search.hide_caches.to_string()} title={label(t, "radarLootNoCachesHint")}
                onclick={click(action, Action::ToggleCaches)}>
                { label(t, "radarLootNoCachesBtn") }
            </button>
        </>
    };
    let clear = html! {
        <button type="button" class="radar-findloot-clear" onclick={click(action, Action::ClearPicks)}>
            { label(t, "radarLootFindClear") }
        </button>
    };
    html! {
        <div class="radar-findloot">
            if search.open {
                <div class="radar-findloot-bar">
                    <input ref={input} type="text" value={search.query.clone()} {oninput} {onkeydown}
                        placeholder={label(t, "radarLootFindPlaceholder")} />
                    { filters.clone() }
                    if search.has_selection { { clear.clone() } }
                </div>
            }
            if !search.picks.is_empty() {
                <div class="radar-findloot-picks">
                    {for search.picks.iter().map(|pick| html! {
                        <button key={pick.id.clone()} type="button" class="radar-findloot-chip" title={pick.hint.clone()}
                            onclick={click(action, Action::TogglePick { id: pick.id.clone() })}>
                            { item_icon(&pick.icon) }
                            <span>{ &pick.name }</span><span>{ "✕" }</span>
                        </button>
                    })}
                    if !search.open {
                        { filters }
                        { clear }
                    }
                </div>
                <div class="radar-findloot-summary">{ &search.summary }</div>
            }
            if search.open && !search.results.is_empty() {
                <div class="radar-findloot-list">
                    {for search.results.iter().map(|result| html! {
                        <button key={result.id.clone()} type="button" class={classes!("radar-findloot-opt", result.active.then_some("on"))}
                            aria-pressed={result.active.to_string()} onclick={click(action, Action::TogglePick { id: result.id.clone() })}>
                            { item_icon(&result.icon) }
                            <span>{ &result.name }</span>
                            <span class="radar-findloot-meta">{ &result.meta }</span>
                        </button>
                    })}
                </div>
            }
        </div>
    }
}

#[function_component]
pub fn MapLootControls(props: &Props<Controls>) -> Html {
    let data = &props.data;
    let input = use_node_ref();
    {
        let input = input.clone();
        use_effect_with(data.search.open, move |open| {
            if *open {
                if let Some(input) = input.cast::<HtmlInputElement>() {
                    let _ = input.focus();
                }
            }
        });
    }
    search_panel(&data.search, &data.t, &props.action, input)
}
