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
struct Advice {
    flea_net: Option<f64>,
    fee: Option<f64>,
    discount: f64,
    keep: Option<Keep>,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    t: crate::panels::Text,
    flea: Option<f64>,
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
    advice: Option<Advice>,
    show_range: bool,
    low: Option<f64>,
    high: Option<f64>,
    show_last: bool,
    highlight_last: bool,
    last: Option<f64>,
    offers: Option<u32>,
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
                    { label(t, "flea") }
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
                <span class="value">{ rubles(card.flea) }</span>
            </div>
            if card.level_open && flea_level.is_some() {
                <div class="player-level-inline card-lvl-edit">
                    <label for="player-level-card" title={label(t, "playerLevelHint")}>{ label(t, "playerLevelShort") }{ ":" }</label>
                    <input id="player-level-card" class="player-level-input" type="number" min={card.level_min.to_string()} max={card.level_max.to_string()}
                        placeholder="1–79" autofocus={true} value={card.level_draft.clone()} oninput={enter_level} onblur={commit} onkeydown={finish_key} />
                    <button type="button" class="player-level-ok" onclick={click(props, LevelAction::Close)}>{ "✓" }</button>
                </div>
            }
            if let Some(advice) = &card.advice {
                if advice.flea_net.is_some() {
                    {{
                        let discount = if advice.discount > 0.0 { format!(" (−{}%)", (advice.discount * 100.0).round()) } else { String::new() };
                        let hint = format!("{} {}{discount}\n{}", label(t, "fleaFee"), rubles(advice.fee), label(t, "fleaFeeHint"));
                        html! {
                            <div class="price sub-price" title={hint}>
                                <span class="label">{ label(t, "fleaNet") }<span class="vendor-name">{ format!(" (−{})", rubles(advice.fee)) }</span></span>
                                <span class="value sub-value">{ rubles(advice.flea_net) }</span>
                            </div>
                        }
                    }}
                }
            }
            if card.show_range && (card.low.is_some() || card.high.is_some()) {
                <div class="price sub-price"><span class="label">{ label(t, "fleaRange24") }</span><span class="value sub-value">{ format!("{} ~ {}", rubles(card.low), rubles(card.high)) }</span></div>
            }
            if card.show_last && card.last.is_some() {
                <div class={classes!("price", (!card.highlight_last).then_some("sub-price"))}>
                    <span class="label">
                        { label(t, "fleaLastLow") }
                        if let Some(offers) = card.offers {
                            <span class="vendor-name">{ format!(" ({offers}{})", label(t, "fleaOffersUnit")) }</span>
                        }
                    </span>
                    <span class={classes!("value", (!card.highlight_last).then_some("sub-value"))}>{ rubles(card.last) }</span>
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
            if let Some(keep) = card.advice.as_ref().and_then(|advice| advice.keep.as_ref()) {
                <div class="sell-advice sell-advice-keep">{ keep_text(card, keep) }</div>
            }
        </>
    }
}
