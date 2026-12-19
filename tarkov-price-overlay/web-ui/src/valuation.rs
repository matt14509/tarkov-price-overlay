use crate::calculations::{js_round, read, write};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use wasm_bindgen::prelude::*;

const DEFAULT_RATES: [f64; 2] = [0.05, 0.05];
const INTELLIGENCE_CENTER_ID: &str = "5d484fdf654e7600691aadf8";
const WEAK_ALTERNATIVES: f64 = 20.0;

#[wasm_bindgen]
pub fn flea_fee_discount(intel_level: f64, management_level: f64) -> f64 {
    if intel_level < 3.0 {
        return 0.0;
    }
    0.3 * (1.0 + management_level.floor().max(0.0).min(51.0) * 0.01)
}

fn fee(
    base_price: Option<f64>,
    sell_price: Option<f64>,
    rates: [f64; 2],
    intel_level: f64,
    management_level: f64,
    count: f64,
    require_all: bool,
) -> Option<f64> {
    let base_price = base_price.filter(|value| *value > 0.0)?;
    let sell_price = sell_price.filter(|value| *value > 0.0)?;
    let quantity = if require_all { 1.0 } else { count };
    let offer_value = base_price * (count / quantity);
    let offer_power = (offer_value / sell_price).log10();
    let requirement_power = (sell_price / offer_value).log10();
    let offer_power = if sell_price < offer_value {
        offer_power.powf(1.08)
    } else {
        offer_power
    };
    let requirement_power = if sell_price >= offer_value {
        requirement_power.powf(1.08)
    } else {
        requirement_power
    };
    let fee = offer_value * rates[0] * 4_f64.powf(offer_power) * quantity
        + sell_price * rates[1] * 4_f64.powf(requirement_power) * quantity;
    let fee = fee - fee * flea_fee_discount(intel_level, management_level);
    fee.is_finite().then(|| js_round(fee))
}

#[wasm_bindgen]
pub fn flea_market_fee(
    base_price: Option<f64>,
    sell_price: Option<f64>,
    rates: JsValue,
    intel_level: f64,
    management_level: f64,
    count: f64,
    require_all: bool,
) -> Result<Option<f64>, JsValue> {
    Ok(fee(
        base_price,
        sell_price,
        read(rates)?,
        intel_level,
        management_level,
        count,
        require_all,
    ))
}

#[derive(Deserialize)]
struct AdviceQuest {
    name: String,
    count: Option<f64>,
    #[serde(default)]
    fir: bool,
    #[serde(default)]
    kappa: bool,
    status: Option<String>,
    alternatives: Option<f64>,
}

impl AdviceQuest {
    fn is_open(&self) -> bool {
        !matches!(self.status.as_deref(), Some("completed" | "failed"))
            && self.alternatives.unwrap_or(1.0) <= WEAK_ALTERNATIVES
    }
}

#[derive(Deserialize)]
struct Trader {
    name: String,
    price: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdviceInput {
    base_price: Option<f64>,
    flea_price: Option<f64>,
    no_flea: Option<bool>,
    rates: Option<[f64; 2]>,
    traders: Vec<Trader>,
    quests: Vec<AdviceQuest>,
    hideout_levels: BTreeMap<String, f64>,
    hideout_mgmt_level: f64,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Keep<'a> {
    Quest {
        name: &'a str,
        count: Option<f64>,
        fir: bool,
        started: bool,
    },
    Kappa {
        name: &'a str,
    },
}

fn quest_reason(quest: &AdviceQuest, started: bool) -> Keep<'_> {
    Keep::Quest {
        name: &quest.name,
        count: quest.count,
        fir: quest.fir,
        started,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Advice<'a> {
    fee: Option<f64>,
    flea_net: Option<f64>,
    discount: f64,
    trader_name: Option<&'a str>,
    trader_price: Option<f64>,
    verdict: &'static str,
    keep: Option<Keep<'a>>,
    margin: Option<f64>,
}

#[wasm_bindgen]
pub fn sell_advice(input: JsValue) -> Result<JsValue, JsValue> {
    let input: AdviceInput = read(input)?;
    let intel_level = input
        .hideout_levels
        .get(INTELLIGENCE_CENTER_ID)
        .copied()
        .unwrap_or(0.0);
    let discount = flea_fee_discount(intel_level, input.hideout_mgmt_level);
    let fee = if !input.no_flea.unwrap_or(false) {
        fee(
            input.base_price,
            input.flea_price,
            input.rates.unwrap_or(DEFAULT_RATES),
            intel_level,
            input.hideout_mgmt_level,
            1.0,
            false,
        )
    } else {
        None
    };
    let flea_net = fee
        .zip(input.flea_price)
        .map(|(fee, price)| (price - fee).max(0.0));
    let best = input
        .traders
        .iter()
        .reduce(|a, b| if b.price > a.price { b } else { a });
    let mut open: Vec<_> = input
        .quests
        .iter()
        .filter(|quest| quest.is_open())
        .collect();
    open.sort_by(|a, b| {
        a.alternatives
            .unwrap_or(1.0)
            .total_cmp(&b.alternatives.unwrap_or(1.0))
    });
    let keep = if let Some(quest) = open
        .iter()
        .find(|quest| quest.status.as_deref() == Some("started"))
    {
        Some(quest_reason(quest, true))
    } else if let Some(quest) = open.iter().find(|quest| quest.kappa) {
        Some(Keep::Kappa { name: &quest.name })
    } else {
        open.first().map(|quest| quest_reason(quest, false))
    };
    let (verdict, margin) = if keep.is_some() {
        ("keep", None)
    } else {
        match (flea_net, best) {
            (Some(flea), Some(trader)) => (
                if flea > trader.price {
                    "flea"
                } else {
                    "trader"
                },
                Some((flea - trader.price).abs()),
            ),
            (Some(_), None) => ("flea", None),
            (None, Some(_)) => ("trader", None),
            (None, None) => ("none", None),
        }
    };
    write(&Advice {
        fee,
        flea_net,
        discount: if fee.is_some() { discount } else { 0.0 },
        trader_name: best.map(|trader| trader.name.as_str()),
        trader_price: best.map(|trader| trader.price),
        verdict,
        keep,
        margin,
    })
}

#[derive(Deserialize)]
struct Hideout {
    station_id: String,
    level: f64,
}

#[wasm_bindgen]
pub fn still_needed(
    quests: JsValue,
    hideout: JsValue,
    levels: JsValue,
) -> Result<JsValue, JsValue> {
    let quests: Vec<AdviceQuest> = read(quests)?;
    let hideout: Vec<Hideout> = read(hideout)?;
    let levels: BTreeMap<String, f64> = read(levels)?;
    let open = quests.iter().filter(|quest| quest.is_open());
    let hideout_open = hideout.iter().any(|entry| {
        levels.get(&entry.station_id).copied().unwrap_or(0.0) < entry.level || levels.is_empty()
    });
    write(
        &serde_json::json!({"any": open.clone().next().is_some() || hideout_open, "kappa": open.into_iter().any(|quest| quest.kappa)}),
    )
}

#[derive(Deserialize, Serialize)]
struct ResetRow {
    key: String,
    name: String,
    reset: f64,
}

#[wasm_bindgen]
pub fn trader_plan_alerts(
    rows: JsValue,
    now: f64,
    lead_minutes: f64,
    notified: JsValue,
) -> Result<JsValue, JsValue> {
    let rows: Vec<ResetRow> = read(rows)?;
    let notified: HashSet<String> = read(notified)?;
    let mut fire = Vec::new();
    let mut next: Option<f64> = None;
    for row in rows {
        if notified.contains(&format!("{}:{}", row.key, row.reset)) {
            continue;
        }
        let left = row.reset - now;
        if left < 30.0 {
            continue;
        }
        let wait = left - lead_minutes * 60.0;
        if wait <= 0.0 {
            fire.push(row);
        } else {
            next = Some(next.map_or(wait, |previous| previous.min(wait)));
        }
    }
    write(&serde_json::json!({"fire": fire, "nextInSec": next.map(f64::ceil)}))
}

#[wasm_bindgen]
pub fn trader_refetch_in_sec(rows: JsValue, now: f64, stale_tries: u32) -> Result<f64, JsValue> {
    let rows: Vec<ResetRow> = read(rows)?;
    let backoff = [120.0, 240.0, 480.0, 600.0];
    if rows.is_empty() {
        return Ok(backoff[3]);
    }
    if rows.iter().any(|row| row.reset <= now) {
        return Ok(backoff[stale_tries.min(3) as usize]);
    }
    let earliest = rows
        .iter()
        .map(|row| row.reset)
        .fold(f64::INFINITY, f64::min);
    Ok(60.0_f64.max((earliest - now).ceil() + 60.0))
}

#[wasm_bindgen]
pub fn trader_minutes_left(reset: f64, now: f64) -> f64 {
    js_round((reset - now) / 60.0).max(1.0)
}
