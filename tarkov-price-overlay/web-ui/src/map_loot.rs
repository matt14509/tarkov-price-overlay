use serde::Deserialize;
use yew::prelude::*;

use crate::map_scene::{pick, Point, Target};
use crate::panels::Props;

#[derive(Clone, PartialEq, Deserialize)]
struct Container {
    center: Point,
    tag: String,
    color: String,
    icon: String,
    opacity: f64,
    rich: bool,
    title: Option<String>,
    floor_badge: Option<String>,
    target: Target,
}

#[derive(Clone, PartialEq, Deserialize)]
struct LooseStyle {
    fill: String,
    stroke: String,
    glow: String,
    high: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct LooseLoot {
    center: Point,
    opacity: f64,
    style: LooseStyle,
    target: Target,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Loot {
    size: f64,
    regular: Vec<Container>,
    loose: Vec<LooseLoot>,
    highlighted: Vec<Container>,
}

fn container_view(props: &Props<Loot>, container: &Container, index: usize, hit: bool) -> Html {
    let key = format!("lt{}{index}", if hit { "h" } else { "r" });
    let click = pick(&props.action, &container.target);
    let opacity = if hit && container.target.loot_kind.is_none() { 1.0 } else { container.opacity }.to_string();
    if props.data.size == 0.0 {
        return html! {
            <g {key} class="radar-lootmark" data-loot={container.tag.clone()} onclick={click} {opacity}>
                if let Some(title) = &container.title { <title>{ title }</title> }
                { container.center.hit_area(6.0) }
                if hit {
                    <circle cx={container.center.x.to_string()} cy={container.center.y.to_string()} r="5.4" fill="rgba(0,229,255,0.22)"
                        stroke="#00e5ff" stroke-width="1.3" class="radar-loot-hit-ring" />
                }
                if container.rich {
                    <circle cx={container.center.x.to_string()} cy={container.center.y.to_string()} r="4.6" fill="rgba(255,212,59,0.2)" stroke="#ffd43b" stroke-width="1.1" />
                }
                { match container.tag.as_str() {
                    "buried-barrel-cache" => html! {
                        <circle cx={container.center.x.to_string()} cy={container.center.y.to_string()} r="2.8" fill={container.color.clone()} stroke="#0b0e12" stroke-width="0.8" />
                    },
                    "ground-cache" => html! {
                        <rect x={(container.center.x - 2.5).to_string()} y={(container.center.y - 2.5).to_string()} width="5" height="5" rx="1" fill={container.color.clone()} stroke="#0b0e12" stroke-width="0.8" />
                    },
                    _ => html! {
                        <rect x={(container.center.x - 1.5).to_string()} y={(container.center.y - 1.5).to_string()} width="3" height="3" rx="1"
                            fill={if hit { "#00e5ff".to_owned() } else { container.color.clone() }} stroke="#000" stroke-width="0.3" />
                    },
                }}
            </g>
        };
    }
    let pad = (props.data.size + 6.0).to_string();
    let stroke = if hit { "#00e5ff" } else if container.rich { "#ffd43b" } else { "#0b0e12" };
    html! {
        <g {key} class="radar-lootmark" data-loot={container.tag.clone()} onclick={click} {opacity}
            transform={format!("translate({} {})", container.center.x - props.data.size / 2.0, container.center.y - props.data.size / 2.0)}>
            if let Some(title) = &container.title { <title>{ title }</title> }
            <rect x="-3" y="-3" width={pad.clone()} height={pad} fill="transparent" />
            if hit {
                <rect x="-2.5" y="-2.5" width={(props.data.size + 5.0).to_string()} height={(props.data.size + 5.0).to_string()} rx={(props.data.size * 0.34).to_string()}
                    fill="none" stroke="#00e5ff" stroke-width="1.7" class="radar-loot-hit-ring" />
            }
            <rect width={props.data.size.to_string()} height={props.data.size.to_string()} rx={(props.data.size * 0.24).to_string()} fill={container.color.clone()}
                {stroke} stroke-width={if hit || container.rich { "1.3" } else { "0.8" }} />
            <path d={container.icon.clone()} transform={format!("translate({} {}) scale({})", props.data.size * 0.12, props.data.size * 0.12, props.data.size * 0.76 / 24.0)}
                fill="#11151b" fill-rule="evenodd" />
            if let Some(floor) = &container.floor_badge {
                <text class="radar-loot-floor" x={(props.data.size + 2.0).to_string()} y="4" text-anchor="middle">{ floor }</text>
            }
        </g>
    }
}

fn loose_view(props: &Props<Loot>, loot: &LooseLoot, index: usize) -> Html {
    let key = format!("ll{index}");
    let click = pick(&props.action, &loot.target);
    if props.data.size == 0.0 {
        return html! {
            <g {key} class="radar-lootmark" data-loot-loose="1" onclick={click} opacity={loot.opacity.to_string()}>
                { loot.center.hit_area(6.0) }
                if loot.style.high {
                    <circle cx={loot.center.x.to_string()} cy={loot.center.y.to_string()} r="4.8" fill={loot.style.glow.clone()} stroke="#fff3bf" stroke-width="0.9" />
                }
                <rect x={(loot.center.x - 2.6).to_string()} y={(loot.center.y - 2.6).to_string()} width="5.2" height="5.2" rx="0.9"
                    transform={format!("rotate(45 {} {})", loot.center.x, loot.center.y)} fill={loot.style.fill.clone()} stroke={loot.style.stroke.clone()} stroke-width="0.8" />
            </g>
        };
    }
    let side = (props.data.size * 0.72).round();
    html! {
        <g {key} class="radar-lootmark" data-loot-loose="1" onclick={click} opacity={loot.opacity.to_string()} transform={format!("translate({} {})", loot.center.x, loot.center.y)}>
            <rect x={(-side).to_string()} y={(-side).to_string()} width={(side * 2.0).to_string()} height={(side * 2.0).to_string()} fill="transparent" />
            if loot.style.high {
                <circle cx="0" cy="0" r={(side * 0.88).to_string()} fill={loot.style.glow.clone()} stroke="#fff3bf" stroke-width="1" />
            }
            <rect x={(-side / 2.0).to_string()} y={(-side / 2.0).to_string()} width={side.to_string()} height={side.to_string()} rx="1.8"
                transform="rotate(45)" fill={loot.style.fill.clone()} stroke={loot.style.stroke.clone()} stroke-width="1.15" />
            <circle cx="0" cy="0" r={(side * 0.2).max(1.4).to_string()} fill={if loot.style.high { "#fff9db" } else { "#1c1400" }} />
        </g>
    }
}

#[function_component]
pub fn MapLoot(props: &Props<Loot>) -> Html {
    html! {
        <>
            {for props.data.regular.iter().enumerate().map(|(index, container)| container_view(props, container, index, false))}
            {for props.data.loose.iter().enumerate().map(|(index, loot)| loose_view(props, loot, index))}
            {for props.data.highlighted.iter().enumerate().map(|(index, container)| container_view(props, container, index, true))}
        </>
    }
}
