use serde::Deserialize;
use yew::prelude::*;

use crate::map_scene::{pick, MapLabel, Outline, Pin, Point, Position, Projection, Target, Viewport};
use crate::panels::Props;

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum HazardKind {
    Zone,
    Sniper,
    Rogue,
    Minefield,
    Border,
    #[serde(other)]
    Other,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Hazard {
    pin: Pin,
    kind: HazardKind,
    outline: Outline,
    holes: Option<Vec<Outline>>,
    unmarked: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct AreaPin {
    pin: Pin,
    outline: Outline,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Extract {
    pin: Pin,
    outline: Outline,
    badge: String,
    zone_fill: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct BtrStop {
    pin: Pin,
    name: String,
    #[serde(default)]
    forecast: bool,
}

#[derive(Clone, PartialEq, Deserialize)]
struct SwitchPin {
    pin: Pin,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Threat {
    p: Position,
    opacity: f64,
    reached: bool,
    radius: f64,
    caption: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct CustomLabel {
    target: Target,
    text: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct MapImage {
    href: String,
    bounds: Vec<Vec<f64>>,
    transform: Vec<f64>,
    rotation: f64,
    opacity: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShieldShape {
    view_box: String,
    outer_fill: String,
    outer_path: String,
    inner_stroke: String,
    inner_path: String,
    runner_fill: String,
    runner_strokes: Vec<ShieldStroke>,
    head: ShieldHead,
}

#[derive(Clone, PartialEq, Deserialize)]
struct ShieldStroke {
    d: String,
    width: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
struct ShieldHead {
    cx: f64,
    cy: f64,
    r: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
struct BadgeSize {
    w: f64,
    h: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
struct SpawnStyle {
    radius: f64,
    fill: String,
    stroke: String,
    inner: String,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Terrain {
    viewport: Viewport,
    mini: bool,
    image: Option<MapImage>,
    hazards: Vec<Hazard>,
    transits: Vec<AreaPin>,
    btr: Vec<BtrStop>,
    #[serde(default)]
    btr_ranges: Vec<Outline>,
    #[serde(default)]
    switches: Vec<SwitchPin>,
    player: Option<Position>,
    threats: Vec<Threat>,
    spawns: Vec<Pin>,
    spawn_style: SpawnStyle,
    extracts: Vec<Extract>,
    #[serde(default)]
    entrances: Vec<[f64; 4]>,
    #[serde(default)]
    untar: Vec<UntarMarker>,
    shield: ShieldShape,
    badge_size: BadgeSize,
    custom_labels: Vec<CustomLabel>,
    draft: Option<[f64; 2]>,
    trail: Outline,
}

#[derive(Clone, PartialEq, Deserialize)]
struct UntarMarker {
    target: Target,
    kind: String,
    outline: Outline,
}

fn image_view(image: &MapImage, projection: &Projection<'_>) -> Option<Html> {
    let [t0, t1, t2, t3, ..] = image.transform.as_slice() else {
        return None;
    };
    let [a, b, ..] = image.bounds.as_slice() else {
        return None;
    };
    let [ax, az, ..] = a.as_slice() else {
        return None;
    };
    let [bx, bz, ..] = b.as_slice() else {
        return None;
    };
    let (sin, cos) = image.rotation.to_radians().sin_cos();
    let project_image = |x, z| (t0 * (x * cos - z * sin) + t1, -t2 * (x * sin + z * cos) + t3);
    let (x0, y0) = project_image(*ax, *az);
    let (x1, y1) = project_image(*bx, *bz);
    let width: f64 = (x1 - x0).abs();
    let height: f64 = (y1 - y0).abs();
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 || *t0 == 0.0 || *t2 == 0.0 {
        return None;
    }

    // Sample the transformed origin and unit vectors to construct the SVG affine matrix.
    let screen = |u: f64, v: f64| {
        let x = (x0.min(x1) + u - t1) / t0;
        let z = (y0.min(y1) + v - t3) / -t2;
        projection.ground(x * cos + z * sin, -x * sin + z * cos)
    };
    let origin = screen(0.0, 0.0);
    let right = screen(1.0, 0.0);
    let down = screen(0.0, 1.0);
    let matrix = format!("matrix({:.4} {:.4} {:.4} {:.4} {:.4} {:.4})", right.x - origin.x, right.y - origin.y, down.x - origin.x, down.y - origin.y, origin.x, origin.y);
    Some(html! {
        <image href={image.href.clone()} width={width.to_string()} height={height.to_string()} preserveAspectRatio="none" transform={matrix}
            opacity={(0.9 * image.opacity).to_string()} style="pointer-events: none" />
    })
}

fn crosshair(point: &Point, rogue: bool) -> Html {
    let color = if rogue { "#ffc94d" } else { "#f5f5f5" };
    html! {
        <>
            { point.hit_area(10.0) }
            <circle cx={point.x.to_string()} cy={point.y.to_string()} r="6" fill="rgba(0,0,0,0.35)" stroke={color} stroke-width="1.2" />
            <line x1={(point.x - 9.0).to_string()} y1={point.y.to_string()} x2={(point.x + 9.0).to_string()} y2={point.y.to_string()} stroke={color} stroke-width="1.2" />
            <line x1={point.x.to_string()} y1={(point.y - 9.0).to_string()} x2={point.x.to_string()} y2={(point.y + 9.0).to_string()} stroke={color} stroke-width="1.2" />
            <circle cx={point.x.to_string()} cy={point.y.to_string()} r="1.5" fill={if rogue { color } else { "#ff4d4d" }} />
        </>
    }
}

fn mine(point: &Point) -> Html {
    html! {
        <>
            { point.hit_area(11.0) }
            {for [0.0_f64, 45.0, 90.0, 135.0].into_iter().map(|angle| {
                let (dy, dx) = angle.to_radians().sin_cos();
                let (dx, dy) = (dx * 8.5, dy * 8.5);
                html! {
                    <g key={angle.to_string()}>
                        <line x1={(point.x - dx).to_string()} y1={(point.y - dy).to_string()} x2={(point.x + dx).to_string()} y2={(point.y + dy).to_string()} stroke="#1a0000" stroke-width="3.4" stroke-linecap="round" />
                        <line x1={(point.x - dx).to_string()} y1={(point.y - dy).to_string()} x2={(point.x + dx).to_string()} y2={(point.y + dy).to_string()} stroke="#ff5a5f" stroke-width="1.6" stroke-linecap="round" />
                    </g>
                }
            })}
            <circle cx={point.x.to_string()} cy={point.y.to_string()} r="5.2" fill="#e5484d" stroke="#1a0000" stroke-width="1.2" />
            <circle cx={(point.x - 1.6).to_string()} cy={(point.y - 1.6).to_string()} r="1.3" fill="#ffd2d2" />
        </>
    }
}

fn hazard_view(props: &Props<Terrain>, projection: &Projection<'_>, hazard: &Hazard, index: usize) -> Html {
    let key = format!("hz{index}");
    let opacity = hazard.pin.opacity.to_string();
    let outlined = hazard.outline.len() >= 3;
    if hazard.kind == HazardKind::Zone {
        if !outlined {
            return Html::default();
        }
        return html! { <polygon {key} class="radar-edhz" points={projection.polygon(&hazard.outline)} fill="rgba(229,72,77,0.2)" stroke="#e5484d" stroke-width="1.2" {opacity} /> };
    }
    let center = projection.at(hazard.pin.target.p);
    if matches!(hazard.kind, HazardKind::Sniper | HazardKind::Rogue) {
        return html! {
            <g {key} class="radar-edhz" onclick={pick(&props.action, &hazard.pin.target)} {opacity}>
                { crosshair(&center, hazard.kind == HazardKind::Rogue) }
                { hazard.pin.label.as_ref().map(MapLabel::view) }
            </g>
        };
    }
    let is_mine = hazard.kind == HazardKind::Minefield;
    if outlined && (hazard.unmarked || is_mine) {
        let shape = html! {
            <path d={projection.area(&hazard.outline, hazard.holes.as_deref().unwrap_or_default())} fill-rule="evenodd"
                fill={if is_mine { "rgba(229,72,77,0.36)" } else { "rgba(229,72,77,0.32)" }} stroke="#e5484d" stroke-width="1.2" stroke-dasharray={(!is_mine).then_some("5 3")} />
        };
        if hazard.unmarked {
            return html! { <g {key} class="radar-edhz" {opacity}>{ shape }</g> };
        }
        return html! {
            <g {key} class="radar-edhz" onclick={pick(&props.action, &hazard.pin.target)} {opacity}>
                { shape }{ mine(&center) }{ hazard.pin.label.as_ref().map(MapLabel::view) }
            </g>
        };
    }
    if is_mine {
        return html! {
            <g {key} class="radar-edhz" onclick={pick(&props.action, &hazard.pin.target)} {opacity}>
                { mine(&center) }{ hazard.pin.label.as_ref().map(MapLabel::view) }
            </g>
        };
    }
    let border = hazard.kind == HazardKind::Border;
    html! {
        <g {key} class="radar-edhz" onclick={pick(&props.action, &hazard.pin.target)} {opacity}>
            if outlined {
                <polygon points={projection.polygon(&hazard.outline)} fill={if border { "rgba(229,72,77,0.32)" } else { "rgba(255,120,40,0.18)" }}
                    stroke={if border { "#e5484d" } else { "#ff9f1c" }} stroke-width={if border { "1.2" } else { "1" }} stroke-dasharray={if border { "5 3" } else { "3 2" }} />
            } else {
                <circle cx={center.x.to_string()} cy={center.y.to_string()} r={if border { "7" } else { "6" }}
                    fill={if border { "rgba(229,72,77,0.36)" } else { "rgba(255,120,40,0.25)" }} stroke={if border { "#e5484d" } else { "#ff9f1c" }}
                    stroke-width={if border { "1.2" } else { "1" }} stroke-dasharray={border.then_some("3 2")} />
            }
            { center.hit_area(9.0) }
            <text x={center.x.to_string()} y={(center.y + if border { 3.5 } else { 3.0 }).to_string()} text-anchor="middle" font-size={if border { "10" } else { "8" }}
                fill={if border { "#ff6b6b" } else { "#ff9f1c" }} font-weight={if border { "800" } else { "700" }}>{ "!" }</text>
            { hazard.pin.label.as_ref().map(MapLabel::view) }
        </g>
    }
}

fn extract_view(props: &Props<Terrain>, projection: &Projection<'_>, extract: &Extract, index: usize) -> Html {
    let center = projection.at(extract.pin.target.p);
    let shield = &props.data.shield;
    let size = &props.data.badge_size;
    html! {
        <g key={format!("ex{index}")} class="radar-edex" onclick={pick(&props.action, &extract.pin.target)} opacity={extract.pin.opacity.to_string()}>
            if extract.outline.len() >= 3 {
                <polygon points={projection.polygon(&extract.outline)} fill={extract.zone_fill.clone()} stroke={extract.badge.clone()} stroke-width="1" />
            }
            { center.hit_area((size.h / 2.0 + 1.0).max(9.0)) }
            <svg x={(center.x - size.w / 2.0).to_string()} y={(center.y - size.h / 2.0).to_string()} width={size.w.to_string()} height={size.h.to_string()} viewBox={shield.view_box.clone()} class="radar-exicon">
                <path d={shield.outer_path.clone()} fill={shield.outer_fill.clone()} />
                <path d={shield.inner_path.clone()} fill={extract.badge.clone()} stroke={shield.inner_stroke.clone()} stroke-width="1.2" />
                <circle cx={shield.head.cx.to_string()} cy={shield.head.cy.to_string()} r={shield.head.r.to_string()} fill={shield.runner_fill.clone()} />
                {for shield.runner_strokes.iter().enumerate().map(|(index, stroke)| html! {
                    <path key={index} d={stroke.d.clone()} fill="none" stroke={shield.runner_fill.clone()} stroke-width={stroke.width.to_string()} stroke-linecap="round" stroke-linejoin="round" />
                })}
            </svg>
            { extract.pin.label.as_ref().map(MapLabel::view) }
        </g>
    }
}

#[function_component]
pub fn MapTerrain(props: &Props<Terrain>) -> Html {
    let projection = props.data.viewport.projection();
    let spawn_style = &props.data.spawn_style;
    let trail: Vec<_> = props.data.trail.iter().map(|[x, z]| projection.ground(*x, *z)).collect();
    html! {
        <>
            { props.data.image.as_ref().and_then(|image| image_view(image, &projection)) }
            {for props.data.entrances.iter().map(|[x1, z1, x2, z2]| {
                let a = projection.ground(*x1, *z1);
                let b = projection.ground(*x2, *z2);
                html! { <line class="radar-building-entrance" x1={a.x.to_string()} y1={a.y.to_string()} x2={b.x.to_string()} y2={b.y.to_string()} pointer-events="none" /> }
            })}
            {for props.data.untar.iter().map(|marker| {
                let center = projection.at(marker.target.p);
                let class = classes!("radar-untar-marker", format!("untar-{}", marker.kind));
                html! {
                    <g {class} onclick={pick(&props.action, &marker.target)}>
                        <title>{ &marker.target.name }</title>
                        if marker.outline.len() >= 3 {
                            <polygon points={projection.polygon(&marker.outline)} />
                        } else if marker.kind == "spawn" {
                            { center.hit_area(7.0) }
                            <polygon transform={format!("translate({} {})", center.x, center.y)} points="0,-5 5,0 0,5 -5,0" />
                        } else {
                            { center.hit_area(9.0) }
                            <circle cx={center.x.to_string()} cy={center.y.to_string()} r="4.5" />
                        }
                    </g>
                }
            })}
            {for props.data.hazards.iter().enumerate().map(|(index, hazard)| hazard_view(props, &projection, hazard, index))}
            {for props.data.transits.iter().enumerate().map(|(index, transit)| {
                let center = projection.at(transit.pin.target.p);
                html! {
                    <g key={format!("tr{index}")} class="radar-edtr" onclick={pick(&props.action, &transit.pin.target)} opacity={transit.pin.opacity.to_string()}>
                        if transit.outline.len() >= 3 {
                            <polygon points={projection.polygon(&transit.outline)} fill="rgba(111,168,220,0.15)" stroke="#6fa8dc" stroke-width="1" />
                        }
                        { center.hit_area(9.0) }
                        <circle cx={center.x.to_string()} cy={center.y.to_string()} r="4" fill="#6fa8dc" stroke="#000" stroke-width="0.8" />
                        { transit.pin.label.as_ref().map(MapLabel::view) }
                    </g>
                }
            })}
            {for props.data.btr_ranges.iter().filter(|range| range.len() >= 2).map(|range| html! {
                <polyline points={projection.polygon(range)} fill="none" stroke="#f9be67" stroke-opacity="0.28" stroke-width="8" stroke-linecap="round" stroke-linejoin="round" pointer-events="none" />
            })}
            {for props.data.switches.iter().enumerate().map(|(index, switch)| {
                let center = projection.at(switch.pin.target.p);
                html! {
                    <g key={format!("switch{index}")} class="radar-btr" onclick={pick(&props.action, &switch.pin.target)} opacity={switch.pin.opacity.to_string()}>
                        { center.hit_area(11.0) }
                        <rect x={(center.x - 6.0).to_string()} y={(center.y - 6.0).to_string()} width="12" height="12" rx="2" fill="#5ac8fa" stroke="#000" />
                        <text x={center.x.to_string()} y={(center.y + 4.0).to_string()} text-anchor="middle" font-size="11" font-weight="800" fill="#092b41">{ "⚡" }</text>
                        <title>{ &switch.pin.target.name }</title>
                    </g>
                }
            })}
            {for props.data.btr.iter().enumerate().map(|(index, stop)| {
                let center = projection.at(stop.pin.target.p);
                html! {
                    <g key={format!("btr{index}")} class="radar-btr" onclick={pick(&props.action, &stop.pin.target)} opacity={stop.pin.opacity.to_string()}>
                        { center.hit_area(10.0) }
                        <rect x={(center.x - 10.0).to_string()} y={(center.y - 5.5).to_string()} width="20" height="11" rx="2.5" fill={if stop.forecast { "#fbd133" } else { "#d9a86c" }} stroke="#000" stroke-width="0.9" />
                        <text x={center.x.to_string()} y={(center.y + 2.6).to_string()} text-anchor="middle" font-size="7" font-weight="800" fill="#2a1a05">{ "BTR" }</text>
                        <text x={(center.x + 13.0).to_string()} y={(center.y + 3.5).to_string()} class="radar-maplabel radar-btrname">{ &stop.name }</text>
                    </g>
                }
            })}
            if let Some(player) = props.data.player.map(|p| projection.at(p)) {
                {for props.data.threats.iter().enumerate().map(|(index, threat)| {
                    let center = projection.at(threat.p);
                    let color = if threat.reached { "#ff4d4d" } else { "#ff8a80" };
                    html! {
                        <g key={format!("pt{index}")} opacity={threat.opacity.to_string()} style="pointer-events: none">
                            if threat.radius > 6.0 {
                                <circle cx={center.x.to_string()} cy={center.y.to_string()} r={threat.radius.to_string()} fill="rgba(255,82,82,0.06)" stroke={color}
                                    stroke-width="1.1" stroke-dasharray="4 4" opacity="0.7" />
                            }
                            <line x1={center.x.to_string()} y1={center.y.to_string()} x2={player.x.to_string()} y2={player.y.to_string()} stroke={color} stroke-width="1.15" stroke-dasharray="3 4" opacity="0.72" />
                            if !props.data.mini {
                                <text x={center.x.to_string()} y={(center.y + 15.0).to_string()} text-anchor="middle" class={classes!("radar-threat-label", threat.reached.then_some("now"))}>{ &threat.caption }</text>
                            }
                        </g>
                    }
                })}
            }
            {for props.data.spawns.iter().enumerate().filter_map(|(index, spawn)| {
                let center = projection.at(spawn.target.p);
                projection.visible(&center, spawn_style.radius + 2.0).then(|| html! {
                    <g key={format!("ps{index}")} class="radar-pmcspn" onclick={pick(&props.action, &spawn.target)} opacity={spawn.opacity.to_string()}>
                        { center.hit_area((spawn_style.radius + 3.0).max(8.0)) }
                        <circle cx={center.x.to_string()} cy={center.y.to_string()} r={spawn_style.radius.to_string()} fill={spawn_style.fill.clone()} stroke={spawn_style.stroke.clone()} stroke-width={if props.data.mini { "1" } else { "1.25" }} />
                        <circle cx={center.x.to_string()} cy={(center.y - spawn_style.radius * 0.24).to_string()} r={(spawn_style.radius * 0.27).to_string()} fill={spawn_style.inner.clone()} />
                        <path d={format!("M {:.2} {:.2} A {:.2} {:.2} 0 0 1 {:.2} {:.2} Z", center.x - spawn_style.radius * 0.48, center.y + spawn_style.radius * 0.56, spawn_style.radius * 0.5, spawn_style.radius * 0.44, center.x + spawn_style.radius * 0.48, center.y + spawn_style.radius * 0.56)} fill={spawn_style.inner.clone()} />
                    </g>
                })
            })}
            {for props.data.extracts.iter().enumerate().map(|(index, extract)| extract_view(props, &projection, extract, index))}
            {for props.data.custom_labels.iter().enumerate().map(|(index, label)| {
                let center = projection.at(label.target.p);
                html! {
                    <g key={format!("ml{index}")} onclick={pick(&props.action, &label.target)}>
                        <circle cx={center.x.to_string()} cy={center.y.to_string()} r="2.4" fill="#ffe082" stroke="#000" stroke-width="0.6" />
                        <text x={center.x.to_string()} y={(center.y - 5.0).to_string()} text-anchor="middle" class="radar-zonename mine">{ &label.text }</text>
                    </g>
                }
            })}
            if let Some([x, z]) = props.data.draft {
                {{
                    let center = projection.ground(x, z);
                    html! { <circle cx={center.x.to_string()} cy={center.y.to_string()} r="5" fill="none" stroke="#ffe082" stroke-width="1.6" stroke-dasharray="2 2" style="pointer-events: none" /> }
                }}
            }
            if trail.len() > 1 {
                <g style="pointer-events: none">
                    <polyline points={trail.iter().map(|point| format!("{},{}", point.x, point.y)).collect::<Vec<_>>().join(" ")} fill="none"
                        stroke="#9be564" stroke-width="1.6" stroke-opacity="0.55" stroke-linejoin="round" stroke-dasharray="1 4" stroke-linecap="round" />
                    {for trail.iter().take(trail.len() - 1).enumerate().map(|(index, point)| html! {
                        <circle key={index} cx={point.x.to_string()} cy={point.y.to_string()} r="1.8" fill="#9be564" opacity="0.6" />
                    })}
                </g>
            }
        </>
    }
}
