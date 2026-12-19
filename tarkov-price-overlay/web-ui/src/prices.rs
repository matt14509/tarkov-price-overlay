use serde::{Deserialize, Serialize};
use web_sys::HtmlInputElement;
use yew::prelude::*;

use crate::panels::{emit, label, rubles, Props};

#[derive(Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Keep {
    Quest { name: String, started: bool, fir: bool },
    Kappa { name: String },
    #[serde(other)]
    Other,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    t: crate::panels::Text,
    flea_last_low: Option<f64>,
    flea_average: Option<f64>,
    flea_offer_count: Option<u32>,
    trader: Option<f64>,
    trader_name: Option<String>,
    flea_level: Option<f64>,
    player_level: Option<f64>,
    level_open: bool,
    level_draft: String,
    level_min: u32,
    level_max: u32,
    no_flea: bool,
    pct: Option<f64>,
    keep: Option<Keep>,
    slot_price: Option<f64>,
    slot_size: Option<String>,
    loot_tier: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum LevelAction {
    #[serde(rename = "toggle_level")]
    Toggle,
    #[serde(rename = "close_level")]
    Close,
    #[serde(rename = "commit_level")]
    Commit,
    #[serde(rename = "update_level")]
    Update { value: String },
}

fn unlock_badge(card: &Card, required: f64) -> (Option<&'static str>, String) {
    let t = &card.t;
    match card.player_level.filter(|level| level.is_finite() && *level > 0.0 && required.is_finite() && required > 0.0) {
        Some(level) if level >= required => (Some("flea-lvl-open"), label(t, "fleaUnlockedHint").replacen("{me}", &level.to_string(), 1)),
        Some(level) => (Some("flea-lvl-locked"), label(t, "fleaLockedHint").replacen("{me}", &level.to_string(), 1).replacen("{req}", &required.to_string(), 1)),
        None => (None, label(t, "fleaLevelClickHint")),
    }
}

fn keep_text(card: &Card, keep: &Keep) -> String {
    match keep {
        Keep::Quest { name, started, fir } => {
            let mut hint = label(&card.t, if *started { "sellKeepQuestStarted" } else { "sellKeepQuest" }).replacen("{name}", name, 1);
            if *fir {
                hint.push_str(" · ");
                hint.push_str(&label(&card.t, "sellFir"));
            }
            hint
        }
        Keep::Kappa { name } => label(&card.t, "sellKeepKappa").replacen("{name}", name, 1),
        Keep::Other => String::new(),
    }
}

fn click(props: &Props<Card>, action: LevelAction) -> Callback<MouseEvent> {
    let callback = props.action.clone();
    Callback::from(move |_| emit(&callback, action.clone()))
}

#[function_component]
pub fn Prices(props: &Props<Card>) -> Html {
    let card = &props.data;
    let t = &card.t;
    let flea_level = card.flea_level.filter(|_| !card.no_flea);
    let flea_label = if card.flea_last_low.is_none() && card.flea_average.is_some() {
        "fleaAverage24h"
    } else {
        "flea"
    };
    let commit = {
        let callback = props.action.clone();
        Callback::from(move |_| emit(&callback, LevelAction::Commit))
    };
    let enter_level = {
        let callback = props.action.clone();
        Callback::from(move |event: InputEvent| emit(&callback, LevelAction::Update { value: event.target_unchecked_into::<HtmlInputElement>().value() }))
    };
    let finish_key = {
        let callback = props.action.clone();
        Callback::from(move |event: KeyboardEvent| {
            if matches!(event.key().as_str(), "Enter" | "Escape") {
                emit(&callback, LevelAction::Close);
            }
        })
    };
    html! {
        <>
            <div class="price">
                <span class="label">
                    { label(t, flea_label) }
                    if let Some(level) = flea_level {
                        {{
                            let (style, hint) = unlock_badge(card, level);
                            html! { <button type="button" class={classes!("vendor-name", "flea-lvl-btn", style)} title={hint} onclick={click(props, LevelAction::Toggle)}>{ format!("Lv{level}") }</button> }
                        }}
                    }
                    if let Some(pct) = card.pct {
                        {{
                            let (arrow, sign, color) = if pct > 0.0 { ("▲", "+", "var(--success-dim)") } else if pct < 0.0 { ("▼", "", "var(--danger)") } else { ("•", "", "var(--text-disabled)") };
                            let percent = if pct == 0.0 { 0.0 } else { pct };
                            html! { <span class="trend" style={format!("color: {color}")}>{ format!(" {arrow} {sign}{percent:.1}%") }</span> }
                        }}
                    }
                </span>
                <span class="value">{ rubles(card.flea_last_low.or(card.flea_average)) }</span>
            </div>
            if let Some(average) = card.flea_average.filter(|_| card.flea_last_low.is_some()) {
                <div class="price sub-price">
                    <span class="label">{ label(t, "fleaAverage24h") }</span>
                    <span class="value sub-value">{ rubles(Some(average)) }</span>
                </div>
            }
            if card.level_open && flea_level.is_some() {
                <div class="player-level-inline card-lvl-edit">
                    <label for="player-level-card" title={label(t, "playerLevelHint")}>{ label(t, "playerLevelShort") }{ ":" }</label>
                    <input id="player-level-card" class="player-level-input" type="number" min={card.level_min.to_string()} max={card.level_max.to_string()}
                        placeholder="1–79" autofocus={true} value={card.level_draft.clone()} oninput={enter_level} onblur={commit} onkeydown={finish_key} />
                    <button type="button" class="player-level-ok" onclick={click(props, LevelAction::Close)}>{ "✓" }</button>
                </div>
            }
            if let Some(count) = card.flea_offer_count.filter(|_| !card.no_flea) {
                <div class="price sub-price">
                    <span class="label">{ label(t, "fleaOfferCount") }</span>
                    <span class="value sub-value">{ count.to_string() }</span>
                </div>
            }
            if let Some(price) = card.slot_price {
                <div class="price sub-price slot-price">
                    <span class="label">
                        { label(t, "slotPrice") }
                        if let Some(size) = &card.slot_size {
                            <span class="vendor-name">{ format!(" ({size})") }</span>
                        }
                    </span>
                    <span class="value">
                        { rubles(Some(price.round())) }
                        if let Some(tier) = &card.loot_tier {
                            <span class={classes!("loot-tier", format!("loot-tier-{tier}"))} title={label(t, "lootTierHint")}>{ tier }</span>
                        }
                    </span>
                </div>
            }
            <div class="price">
                <span class="label">
                    { label(t, "trader") }
                    if let Some(name) = card.trader_name.as_ref().filter(|name| !name.is_empty()) {
                        <span class="vendor-name">{ format!(" ({name})") }</span>
                    }
                </span>
                <span class="value">{ rubles(card.trader) }</span>
            </div>
            if let Some(keep) = &card.keep {
                <div class="sell-advice sell-advice-keep">{ keep_text(card, keep) }</div>
            }
        </>
    }
}
