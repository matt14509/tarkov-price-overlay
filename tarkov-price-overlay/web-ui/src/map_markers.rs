use serde::{Deserialize, Serialize};
use yew::prelude::*;

use crate::map_scene::MapLabel;
use crate::panels::{emit, Props};

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Document {
    index: usize,
    x: f64,
    y: f64,
    other_floor: bool,
    target: Pick,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Quest {
    x: f64,
    y: f64,
    story: bool,
    alternative: bool,
    stale: bool,
    floor: Option<String>,
    label: Option<MapLabel>,
    target: Pick,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Friend {
    mid: String,
    x: f64,
    y: f64,
    heading: Option<f64>,
    color: String,
    faded: bool,
    flash: bool,
    target: Pick,
}

#[derive(Clone, PartialEq, Deserialize)]
struct PartyQuest {
    x: f64,
    y: f64,
    color: String,
    other: bool,
    target: Pick,
}

#[derive(Clone, PartialEq, Deserialize)]
struct KeySpawn {
    x: f64,
    y: f64,
    color: String,
    label: String,
    other: bool,
    target: Pick,
}

#[derive(Clone, PartialEq, Deserialize)]
struct ReferenceMarker {
    x: f64,
    y: f64,
    target: Pick,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Arrow {
    key: String,
    radius: f64,
    angle_deg: f64,
    story: bool,
    other_floor: bool,
    target: Pick,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Player {
    x: f64,
    y: f64,
    heading: Option<f64>,
    big: bool,
    arrow_radius: f64,
    arrows: Vec<Arrow>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Markers {
    #[serde(default)]
    documents: Vec<Document>,
    quests: Vec<Quest>,
    #[serde(default, rename = "partyQuests")]
    party_quests: Vec<PartyQuest>,
    #[serde(default, rename = "keySpawns")]
    key_spawns: Vec<KeySpawn>,
    friends: Vec<Friend>,
    player: Option<Player>,
    reference: Option<ReferenceMarker>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Pick {
    name: String,
    p: [f64; 3],
    quest_id: Option<String>,
    floor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reference_quest: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    document: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    party_quest: Option<String>,
}

fn quest_color(story: bool) -> &'static str {
    if story { "#d6a6ff" } else { "#f0c040" }
}

#[function_component]
pub fn MapMarkers(props: &Props<Markers>) -> Html {
    let pick = |event: &Pick| {
        let callback = props.action.clone();
        let event = event.clone();
        Callback::from(move |_| emit(&callback, &event))
    };
    html! {
        <>
            if let Some(reference) = &props.data.reference {
                <g class="radar-reference-marker" transform={format!("translate({} {})", reference.x, reference.y)} onclick={pick(&reference.target)}>
                    <title>{ &reference.target.name }</title>
                    <circle r="12" fill="#152b32" stroke="#8be6f4" stroke-width="2" />
                    <path d="M-6 0h12M0-6v12" fill="none" stroke="#8be6f4" stroke-width="2" />
                </g>
            }
            {for props.data.documents.iter().map(|document| html! {
                <g key={format!("doc{}", document.index)} class="radar-document" transform={format!("translate({} {})", document.x, document.y)} opacity={if document.other_floor { "0.35" } else { "1" }} onclick={pick(&document.target)}>
                    <title>{ &document.target.name }</title>
                    <circle r="8" fill="transparent" />
                    <path d="M-4.5-6 H1 L4.5-2.5 V6 H-4.5 Z" class="radar-document-sheet" />
                    <path d="M1-6 V-2.5 H4.5 M-2 0 H2 M-2 2.5 H2" class="radar-document-lines" />
                </g>
            })}
            {for props.data.key_spawns.iter().enumerate().map(|(index, spawn)| html! {
                <g key={format!("key-spawn-{index}")} class="radar-key-spawn" transform={format!("translate({} {})", spawn.x, spawn.y)} opacity={if spawn.other { "0.35" } else { "1" }} onclick={pick(&spawn.target)}>
                    <title>{ &spawn.target.name }</title>
                    <circle r="8" fill="#152b32" stroke={spawn.color.clone()} stroke-width="2" />
                    <path d="M-3-2a2.5 2.5 0 1 0 4 2l5 5m-1-2 2-2" stroke={spawn.color.clone()} fill="none" stroke-width="1.5" stroke-linecap="round" />
                    <text y="-10" text-anchor="middle" font-size="10" fill={spawn.color.clone()} stroke="#111" stroke-width="2" paint-order="stroke">{ &spawn.label }</text>
                </g>
            })}
            {for props.data.quests.iter().enumerate().map(|(index, quest)| html! {
                <g key={format!("q{index}")} class="radar-quest-marker" onclick={pick(&quest.target)}>
                    <g opacity={((if quest.floor.is_some() { 0.3 } else { 1.0 }) * (if quest.stale { 0.5 } else { 1.0 })).to_string()}>
                        <circle cx={quest.x.to_string()} cy={quest.y.to_string()} r="9" fill="transparent" />
                        if quest.alternative {
                            <circle cx={quest.x.to_string()} cy={quest.y.to_string()} r="4" fill="#000" fill-opacity="0.35" stroke="#f0c040" stroke-width="1.8" />
                        } else {
                            <circle cx={quest.x.to_string()} cy={quest.y.to_string()} r="5" fill={quest_color(quest.story)} stroke="#000" stroke-width="0.8" />
                        }
                        { quest.label.as_ref().map(MapLabel::view) }
                    </g>
                    if let Some(floor) = &quest.floor {
                        <text x={(quest.x + 7.0).to_string()} y={(quest.y - 5.0).to_string()} class="radar-qfloor">{ floor }</text>
                    }
                </g>
            })}
            {for props.data.party_quests.iter().map(|quest| html! {
                <g key={format!("party-{}", quest.target.party_quest.as_deref().unwrap_or_default())} class="radar-party-quest"
                    transform={format!("translate({} {})", quest.x, quest.y)}
                    opacity={if quest.other { "0.35" } else { "1" }} onclick={pick(&quest.target)}>
                    <title>{ &quest.target.name }</title>
                    <path d="M0-9 L9 0 0 9 -9 0Z" fill="none" stroke="#000" stroke-width="4.5" pointer-events="stroke" />
                    <path d="M0-9 L9 0 0 9 -9 0Z" fill="none" stroke={quest.color.clone()} stroke-width="2.5" pointer-events="none" />
                </g>
            })}
            {for props.data.friends.iter().map(|friend| html! {
                    <g key={format!("fr-{}", friend.mid)} class={classes!("radar-friend", friend.flash.then_some("flash"))}
                        opacity={if friend.faded { "0.4" } else { "1" }} onclick={pick(&friend.target)}>
                        <circle cx={friend.x.to_string()} cy={friend.y.to_string()} r="12" fill="transparent" />
                        if let Some(h) = friend.heading {
                            <path d={format!("M {x} {} L {} {} L {} {} Z", friend.y - 11.0, friend.x + 4.5, friend.y - 4.0, friend.x - 4.5, friend.y - 4.0, x=friend.x)}
                                fill={friend.color.clone()} stroke="#000" stroke-width="0.8" transform={format!("rotate({h} {} {})", friend.x, friend.y)} />
                        }
                        <circle cx={friend.x.to_string()} cy={friend.y.to_string()} r="5.5" fill={friend.color.clone()} stroke="#000" stroke-width="1.2" class="radar-friend-dot" />
                        <text x={(friend.x + 8.0).to_string()} y={(friend.y + 3.5).to_string()} class="radar-friendlabel" fill={friend.color.clone()}>{ &friend.target.name }</text>
                    </g>
            })}
            if let Some(player) = &props.data.player {
                {{
                    let k = if player.big { 1.4 } else { 1.0 };
                    let class = classes!("radar-me", player.big.then_some("big"));
                    html! {
                        <>
                            if !player.arrows.is_empty() {
                                <g>
                                    <circle cx={player.x.to_string()} cy={player.y.to_string()} r={player.arrow_radius.to_string()} fill="none"
                                        stroke="rgba(240,192,64,0.22)" stroke-width="0.8" stroke-dasharray="2 3" pointer-events="none" />
                                    {for player.arrows.iter().map(|arrow| {
                                        let center_y = player.y - arrow.radius;
                                        html! {
                                            <g key={arrow.key.clone()} class="radar-qarrow" opacity={if arrow.other_floor { "0.55" } else { "0.95" }}
                                                transform={format!("rotate({:.1} {} {})", arrow.angle_deg, player.x, player.y)} onclick={pick(&arrow.target)}>
                                                <circle cx={player.x.to_string()} cy={center_y.to_string()} r="7" fill="transparent" />
                                                <path d={format!("M {x} {} L {} {} L {x} {} L {} {} Z", center_y - 5.5, player.x + 4.2, center_y + 3.0, center_y + 0.8, player.x - 4.2, center_y + 3.0, x=player.x)}
                                                    fill={quest_color(arrow.story)} stroke="#000" stroke-width="0.9" stroke-linejoin="round" />
                                            </g>
                                        }
                                    })}
                                </g>
                            }
                            <g>
                                if let Some(h) = player.heading {
                                    <path d={format!("M {x} {} L {} {} L {x} {} L {} {} Z", player.y - 12.0 * k, player.x + 8.0 * k, player.y + 8.0 * k, player.y + 4.0 * k, player.x - 8.0 * k, player.y + 8.0 * k, x=player.x)}
                                        class={class} transform={format!("rotate({h} {} {})", player.x, player.y)} />
                                } else {
                                    <circle cx={player.x.to_string()} cy={player.y.to_string()} r={(6.0 * k).to_string()} class={class} />
                                }
                            </g>
                        </>
                    }
                }}
            }
        </>
    }
}
