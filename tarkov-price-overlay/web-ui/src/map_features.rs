use serde::Deserialize;
use yew::prelude::*;

use crate::map_scene::{pick, MapLabel, Outline, Pin, Point, Position, Viewport};
use crate::panels::Props;

const CULT_COLOR: &str = "#a97cf0";
const BOSS_COLOR: &str = "#e53935";
const BOSS_PADDING: f64 = 14.0;
const BOSS_ARC_POINTS: usize = 14;

#[derive(Clone, PartialEq, Deserialize)]
struct MapSwitch {
    pin: Pin,
    text: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Lock {
    pin: Pin,
    owned: bool,
    has_loot: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Boss {
    pin: Pin,
    cult: bool,
    badge: bool,
    points: Outline,
    polygon: bool,
    round: Option<f64>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct RoamingBoss {
    center: Point,
    text: String,
    cult: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct ZoneName {
    p: Position,
    offset: f64,
    name: String,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    viewport: Viewport,
    text_scale: f64,
    switch_exit: Option<Position>,
    switches: Vec<MapSwitch>,
    locks: Vec<Lock>,
    bosses: Vec<Boss>,
    roaming_bosses: Vec<RoamingBoss>,
    zones: Vec<ZoneName>,
    matching_locks: Vec<Pin>,
}

fn rounded_polygon(points: &[[f64; 2]], radius: f64) -> Outline {
    let mut outline = Vec::with_capacity(points.len() * 7);
    for (index, &[x, z]) in points.iter().enumerate() {
        let [prev_x, prev_z] = points[(index + points.len() - 1) % points.len()];
        let [next_x, next_z] = points[(index + 1) % points.len()];
        let prev_len = (prev_x - x).hypot(prev_z - z);
        let next_len = (next_x - x).hypot(next_z - z);
        let trim = radius.min(prev_len / 2.0).min(next_len / 2.0);
        if trim <= 0.0 {
            outline.push([x, z]);
            continue;
        }
        let start = [x + (prev_x - x) / prev_len * trim, z + (prev_z - z) / prev_len * trim];
        let end = [x + (next_x - x) / next_len * trim, z + (next_z - z) / next_len * trim];
        for sample in 0..=6 {
            let t = f64::from(sample) / 6.0;
            let u = 1.0 - t;
            outline.push([u * u * start[0] + 2.0 * u * t * x + t * t * end[0], u * u * start[1] + 2.0 * u * t * z + t * t * end[1]]);
        }
    }
    outline
}

fn half_hull(points: impl Iterator<Item = [f64; 2]>) -> Outline {
    let mut edge: Outline = Vec::new();
    for [x, z] in points {
        while let [.., [ox, oz], [ax, az]] = edge.as_slice() {
            if (ax - ox) * (z - oz) - (az - oz) * (x - ox) > 0.0 {
                break;
            }
            edge.pop();
        }
        edge.push([x, z]);
    }
    edge.pop();
    edge
}

fn boss_outline(boss: &Boss) -> Outline {
    if boss.polygon && boss.points.len() >= 3 {
        if let Some(radius) = boss.round.filter(|radius| *radius > 0.0) {
            return rounded_polygon(&boss.points, radius);
        }
        return boss.points.clone();
    }
    // Pad each spawn by a circle, then use a monotone-chain hull to join them.
    let offsets: Vec<_> = (0..BOSS_ARC_POINTS).map(|k| {
        let (sin, cos) = (k as f64 / BOSS_ARC_POINTS as f64 * std::f64::consts::TAU).sin_cos();
        [cos * BOSS_PADDING, sin * BOSS_PADDING]
    }).collect();
    let mut ring: Outline = boss.points.iter().flat_map(|&[x, z]| offsets.iter().map(move |[dx, dz]| [x + dx, z + dz])).collect();
    ring.sort_by(|[x, z], [other_x, other_z]| x.total_cmp(other_x).then(z.total_cmp(other_z)));
    let mut outline = half_hull(ring.iter().copied());
    outline.extend(half_hull(ring.iter().rev().copied()));
    outline
}

fn boss_badge(center: &Point, cult: bool) -> Html {
    if cult {
        html! {
            <g transform={format!("translate({} {})", center.x, center.y)}>
                <circle r="10" fill="#24122f" stroke={CULT_COLOR} stroke-width="1.4" />
                <path d="M1.2 -9.4 C3.4 -7.2 4.9 -4 4.8 -0.8 C4.7 1.2 4.2 2.6 3.6 3.6 C5.6 4.6 7.2 6 7.8 8 L-7.8 8 C-7.2 6 -5.6 4.6 -3.6 3.6 C-4.2 2.6 -4.7 1.2 -4.8 -0.8 C-4.9 -4.4 -2.6 -7.6 1.2 -9.4 Z" fill="#d9c6ff" />
                <path d="M0.4 -7.6 C2.6 -5.6 3.9 -3 3.8 -0.6 C3.7 2 2.2 4.2 0 5.2 C-2.2 4.2 -3.7 2 -3.8 -0.6 C-3.9 -3.4 -2.2 -6 0.4 -7.6 Z" fill="#0b0610" />
                <path d="M0 5.2 L-1.5 8 L1.5 8 Z" fill="#0b0610" />
                <circle cx="-1.35" cy="-0.4" r="0.7" fill="#ff4d4d" />
                <circle cx="1.35" cy="-0.4" r="0.7" fill="#ff4d4d" />
            </g>
        }
    } else {
        html! {
            <g>
                <circle cx={center.x.to_string()} cy={center.y.to_string()} r="9" fill={BOSS_COLOR} stroke="#3a0606" stroke-width="1.4" />
                <text x={center.x.to_string()} y={(center.y + 4.3).to_string()} text-anchor="middle" font-size="12" fill="#1c0303" font-weight="700">{ "☠" }</text>
            </g>
        }
    }
}

#[function_component]
pub fn MapFeatures(props: &Props<Features>) -> Html {
    let projection = props.data.viewport.projection();
    html! {
        <>
            if let Some(exit) = props.data.switch_exit.map(|p| projection.at(p)) {
                {for props.data.switches.iter().enumerate().map(|(index, step)| {
                    let center = projection.at(step.pin.target.p);
                    let many = props.data.switches.len() > 1;
                    html! {
                        <g key={format!("sw{index}")} onclick={pick(&props.action, &step.pin.target)} opacity={step.pin.opacity.to_string()}>
                            <line x1={exit.x.to_string()} y1={exit.y.to_string()} x2={center.x.to_string()} y2={center.y.to_string()} stroke="#ffa726" stroke-width="1.3" stroke-dasharray="4 3" opacity="0.75" />
                            <circle cx={center.x.to_string()} cy={center.y.to_string()} r="9" fill="#ffa726" stroke="#3a2000" stroke-width="1.4" class="radar-keyring" />
                            <text x={center.x.to_string()} y={(center.y + 4.0).to_string()} text-anchor="middle" font-size={if many { "11" } else { "12" }} font-weight="700" fill="#1c1200">
                                { if many { (index + 1).to_string() } else { "⚡".to_owned() } }
                            </text>
                            <text x={(center.x + 12.0).to_string()} y={(center.y + 4.0).to_string()} font-size={(10.0 * props.data.text_scale).to_string()} font-weight="700"
                                fill="#ffa726" stroke="rgba(0,0,0,0.85)" stroke-width="2.6" paint-order="stroke">{ &step.text }</text>
                        </g>
                    }
                })}
            }
            {for props.data.locks.iter().enumerate().map(|(index, lock)| {
                let center = projection.at(lock.pin.target.p);
                html! {
                    <g key={format!("lk{index}")} onclick={pick(&props.action, &lock.pin.target)} opacity={lock.pin.opacity.to_string()}>
                        { center.hit_area(8.0) }
                        <rect x={(center.x - 3.0).to_string()} y={(center.y - 3.0).to_string()} width="6" height="6"
                            fill={if lock.owned { "#7dff9a" } else { "#c08cff" }} stroke={if lock.has_loot { "#fff" } else { "#000" }}
                            stroke-width={if lock.has_loot { "1" } else { "0.7" }} transform={format!("rotate(45 {} {})", center.x, center.y)} />
                    </g>
                }
            })}
            {for props.data.bosses.iter().enumerate().map(|(index, boss)| html! {
                <g key={format!("boss{index}")} class="radar-bosszone" opacity={boss.pin.opacity.to_string()} onclick={pick(&props.action, &boss.pin.target)}>
                    <polygon points={projection.polygon(&boss_outline(boss))} fill={if boss.cult { "rgba(150,100,230,0.16)" } else { "rgba(229,57,53,0.17)" }}
                        stroke={if boss.cult { CULT_COLOR } else { BOSS_COLOR }} stroke-width="1.2" stroke-linejoin="round" pointer-events="none" />
                    if boss.badge {
                        { boss_badge(&projection.at(boss.pin.target.p), boss.cult) }
                    }
                    { boss.pin.label.as_ref().map(MapLabel::view) }
                </g>
            })}
            {for props.data.roaming_bosses.iter().enumerate().map(|(index, boss)| html! {
                <g key={format!("any{index}")} class="radar-bosszone">
                    <circle cx={boss.center.x.to_string()} cy={boss.center.y.to_string()} r="12.5" fill="none" stroke={if boss.cult { CULT_COLOR } else { BOSS_COLOR }}
                        stroke-width="1.1" stroke-dasharray="3 2" />
                    { boss_badge(&boss.center, boss.cult) }
                    <text x={(boss.center.x + 17.0).to_string()} y={(boss.center.y + 3.5).to_string()} class="radar-maplabel">{ &boss.text }</text>
                </g>
            })}
            {for props.data.zones.iter().enumerate().map(|(index, zone)| {
                let center = projection.at(zone.p);
                html! { <text key={format!("zn{index}")} x={center.x.to_string()} y={(center.y + zone.offset).to_string()} text-anchor="middle" class="radar-zonename">{ &zone.name }</text> }
            })}
            {for props.data.matching_locks.iter().enumerate().map(|(index, lock)| {
                let center = projection.at(lock.target.p);
                html! {
                    <g key={format!("kl{index}")} onclick={pick(&props.action, &lock.target)} opacity={lock.opacity.to_string()}>
                        <circle cx={center.x.to_string()} cy={center.y.to_string()} r="11" fill="none" stroke="#ffd34d" stroke-width="1.6" class="radar-keyring" />
                        <rect x={(center.x - 4.5).to_string()} y={(center.y - 4.5).to_string()} width="9" height="9" fill="#ffd34d" stroke="#000"
                            stroke-width="0.8" transform={format!("rotate(45 {} {})", center.x, center.y)} />
                        { lock.label.as_ref().map(MapLabel::view) }
                    </g>
                }
            })}
        </>
    }
}
