use indexmap::{IndexMap, IndexSet};
use serde::Deserialize;
use yew::prelude::*;

use crate::panels::{emit, label, Props, Text};

const CONDITIONS: [(&str, &str); 9] = [
    ("lever", "radarSwitch"),
    ("key", "radarKey"),
    ("flare", "radarFlare"),
    ("item", "radarItem"),
    ("paid", "radarPaid"),
    ("coop", "radarCoop"),
    ("nobag", "radarNoBag"),
    ("climb", "radarClimb"),
    ("time", "radarTime"),
];

#[derive(Clone, PartialEq, Deserialize)]
pub(crate) struct Target {
    kind: String,
    name: String,
    task: Option<String>,
    faction: Option<String>,
    cond: Option<Vec<String>>,
    keys: Option<Vec<String>>,
    alt: Option<bool>,
    switch: Option<bool>,
    paid: Option<bool>,
}

impl Target {
    pub(crate) fn is_exit(&self, side: Option<&str>) -> bool {
        self.kind == "extract" && (side.is_none() || self.faction.as_deref().is_none_or(|faction| faction.is_empty() || faction == "shared" || Some(faction) == side))
    }

    pub(crate) fn conditions(&self, t: &Text) -> Vec<String> {
        CONDITIONS.iter().filter(|(tag, _)| {
            self.cond.as_ref().map_or((*tag == "lever" && self.switch == Some(true)) || (*tag == "paid" && self.paid == Some(true)), |tags| tags.iter().any(|value| value == *tag))
        }).map(|(_, key)| {
            t.get(*key).map(String::as_str).unwrap_or(key).trim_start_matches(|character: char| character == '·' || character.is_whitespace()).to_owned()
        }).collect()
    }

    pub(crate) fn has_condition(&self, tag: &str) -> bool {
        self.cond.as_ref().is_some_and(|tags| tags.iter().any(|value| value == tag))
    }
}

#[derive(Clone, PartialEq, Deserialize)]
struct Boss {
    name: String,
    chance: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
pub(crate) struct BossZone {
    #[serde(default)]
    bosses: Vec<Boss>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Plan {
    id: String,
    name: String,
    spawn: Option<String>,
    stops: usize,
}

#[derive(Clone, PartialEq, Deserialize)]
struct PlanKey {
    name: String,
    own: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    t: Text,
    map_name: String,
    raid_min: Option<f64>,
    side: Option<String>,
    targets: Vec<Target>,
    bosses: Vec<BossZone>,
    mines: usize,
    snipers: usize,
    plans: Vec<Plan>,
    plan_id: Option<String>,
    plan_keys: Vec<PlanKey>,
    show_plans: bool,
}

struct Quest<'a> {
    name: &'a str,
    objectives: usize,
    keys: IndexSet<&'a str>,
}

pub(crate) fn boss_text(t: &Text, zones: &[BossZone], mines: usize, snipers: usize) -> String {
    let mut bosses = IndexMap::<&str, f64>::new();
    for boss in zones.iter().flat_map(|zone| &zone.bosses) {
        let current = bosses.entry(&boss.name).or_default();
        *current = current.max(boss.chance);
    }
    let mut sorted: Vec<_> = bosses.into_iter().collect();
    sorted.sort_by(|first, second| second.1.total_cmp(&first.1));
    let mut danger = if sorted.is_empty() { label(t, "radarPrepNoBoss") } else { sorted.iter().map(|(name, chance)| format!("☠ {name} {}%", (chance * 100.0).round())).collect::<Vec<_>>().join(" · ") };
    if mines > 0 {
        danger.push_str(&format!(" · ⚠ {}", label(t, "radarPrepMines").replacen("{n}", &mines.to_string(), 1)));
    }
    if snipers > 0 {
        danger.push_str(&format!(" · ⌖ {}", label(t, "radarPrepSnipers").replacen("{n}", &snipers.to_string(), 1)));
    }
    danger
}

#[function_component]
pub fn RaidPrep(props: &Props<Card>) -> Html {
    let card = &props.data;
    let t = &card.t;
    let mut quests = IndexMap::<&str, Quest<'_>>::new();
    let mut quest_keys = IndexSet::<&str>::new();
    for target in card.targets.iter().filter(|target| target.kind == "quest" && target.alt != Some(true)) {
        let quest = quests.entry(target.task.as_deref().unwrap_or(&target.name)).or_insert_with(|| Quest { name: &target.name, objectives: 0, keys: IndexSet::new() });
        quest.objectives += 1;
        if let Some(keys) = &target.keys {
            quest.keys.extend(keys.iter().map(String::as_str));
            quest_keys.extend(keys.iter().map(String::as_str));
        }
    }
    let exits: Vec<_> = card.targets.iter().filter(|target| target.is_exit(card.side.as_deref())).collect();
    let mut open = Vec::new();
    let mut conditional = Vec::new();
    for exit in &exits {
        let conditions = exit.conditions(t);
        if conditions.is_empty() {
            open.push(exit.name.as_str());
        } else {
            conditional.push((exit.name.as_str(), conditions));
        }
    }
    let mut bring = Vec::new();
    if !quest_keys.is_empty() {
        bring.push(format!("🔑 {}: {}", label(t, "radarPrepQuestKeys"), quest_keys.into_iter().collect::<Vec<_>>().join(", ")));
    }
    if !card.plan_keys.is_empty() {
        let keys = card.plan_keys.iter().map(|key| format!("{}{}", key.name, if key.own { " ✓" } else { "" })).collect::<Vec<_>>().join(", ");
        bring.push(format!("🔑 {}: {keys}", label(t, "radarPlanKeys")));
    }
    for (tag, key) in [("flare", "radarPrepFlare"), ("climb", "radarPrepClimb")] {
        if exits.iter().any(|exit| exit.has_condition(tag)) {
            bring.push(label(t, key));
        }
    }
    html! {
        <div class="radar-prep">
            <div class="radar-prep-h">
                <b>{ &card.map_name }</b>
                if let Some(minutes) = card.raid_min.filter(|minutes| *minutes != 0.0) {
                    <span>{ " · " }{ label(t, "radarPrepRaid").replacen("{n}", &minutes.to_string(), 1) }</span>
                }
                if let Some(side) = &card.side {
                    <span>{ " · " }{ label(t, if side == "scav" { "radarSideScav" } else { "radarSidePmc" }) }</span>
                }
            </div>
            <section>
                <h4>{ label(t, "radarPrepQuests") }{ " " } if !quests.is_empty() { <i>{ quests.len() }</i> }</h4>
                if quests.is_empty() {
                    <p class="dim">{ label(t, "radarPrepNoQuests") }</p>
                } else {
                    <ul>
                        {for quests.iter().take(12).map(|(id, quest)| html! {
                            <li key={*id}>
                                { quest.name }{ (quest.objectives > 1).then(|| format!(" ×{}", quest.objectives)) }
                                if !quest.keys.is_empty() {
                                    <span class="key">{ " 🔑 " }{ quest.keys.iter().copied().collect::<Vec<_>>().join(", ") }</span>
                                }
                            </li>
                        })}
                        if quests.len() > 12 {
                            <li class="dim">{ format!("+{}", quests.len() - 12) }</li>
                        }
                    </ul>
                }
            </section>
            if !bring.is_empty() {
                <section><h4>{ label(t, "radarPrepBring") }</h4><ul>{for bring.into_iter().map(|line| html! { <li>{ line }</li> })}</ul></section>
            }
            <section>
                <h4>{ label(t, "radarPrepExits") }{ " " }<i>{ exits.len() }</i></h4>
                if !open.is_empty() {
                    <p>{ label(t, "radarPrepExitsOpen") }{ ": " }{ open.join(", ") }</p>
                }
                if !conditional.is_empty() {
                    <ul>{for conditional.iter().map(|(name, conditions)| html! { <li>{ *name }{ " " }<span class="cond">{ conditions.join(" · ") }</span></li> })}</ul>
                }
                if exits.is_empty() {
                    <p class="dim">{ label(t, "radarPrepNoData") }</p>
                }
            </section>
            <section><h4>{ label(t, "radarPrepDanger") }</h4><p>{ boss_text(t, &card.bosses, card.mines, card.snipers) }</p></section>
            if card.show_plans {
                <section>
                    <h4>{ label(t, "radarPlan") }{ " " } if !card.plans.is_empty() { <i>{ card.plans.len() }</i> }</h4>
                    if card.plans.is_empty() {
                        <p class="dim">{ label(t, "radarPrepNoPlan") }</p>
                    } else {
                        <div class="radar-prep-plans">
                            {for card.plans.iter().map(|plan| {
                                let action = props.action.clone();
                                let id = plan.id.clone();
                                let pick = Callback::from(move |_| emit(&action, &id));
                                html! {
                                    <button key={plan.id.clone()} type="button" class={classes!((card.plan_id.as_ref() == Some(&plan.id)).then_some("on"))} onclick={pick}>
                                        { if plan.name.is_empty() { label(t, "radarPlan") } else { plan.name.clone() } }
                                        { plan.spawn.as_ref().filter(|spawn| !spawn.is_empty()).map(|_| " ⚑") }{ format!(" ({})", plan.stops) }
                                    </button>
                                }
                            })}
                        </div>
                    }
                </section>
            }
        </div>
    }
}
