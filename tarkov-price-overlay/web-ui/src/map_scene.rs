use js_sys::Function;
use serde::{Deserialize, Serialize};
use yew::prelude::*;

use crate::panels::emit;

pub type Position = [f64; 3];
pub type Outline = Vec<[f64; 2]>;

#[derive(Clone, PartialEq, Deserialize, Serialize)]
pub struct SwitchStep {
    id: String,
    kind: String,
    pub p: Position,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub name: String,
    pub p: Position,
    pub en: Option<String>,
    pub sw: Option<Vec<SwitchStep>>,
    pub key_id: Option<String>,
    pub label_idx: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loot_kind: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loot_rich: bool,
}

pub fn pick(action: &Function, target: &Target) -> Callback<MouseEvent> {
    let action = action.clone();
    let target = target.clone();
    Callback::from(move |_| emit(&action, &target))
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct MapLabel {
    text: String,
    lx: f64,
    ly: f64,
    cls: Option<String>,
}

impl MapLabel {
    pub fn view(&self) -> Html {
        html! {
            <text x={self.lx.to_string()} y={self.ly.to_string()} class={classes!("radar-maplabel", self.cls.clone())}>{ &self.text }</text>
        }
    }
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Pin {
    pub target: Target,
    pub opacity: f64,
    pub label: Option<MapLabel>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Viewport {
    cx: f64,
    cz: f64,
    pub scale: f64,
    pub width: f64,
    pub height: f64,
    rotation: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn hit_area(&self, radius: f64) -> Html {
        html! { <circle cx={self.x.to_string()} cy={self.y.to_string()} r={radius.to_string()} fill="transparent" /> }
    }
}

pub struct Projection<'a> {
    pub view: &'a Viewport,
    sin: f64,
    cos: f64,
}

impl Viewport {
    pub fn projection(&self) -> Projection<'_> {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        Projection { view: self, sin, cos }
    }
}

impl Projection<'_> {
    pub fn ground(&self, x: f64, z: f64) -> Point {
        let dx = x - self.view.cx;
        let dz = z - self.view.cz;
        Point {
            x: self.view.width / 2.0 + (dx * self.cos - dz * self.sin) * self.view.scale,
            y: self.view.height / 2.0 - (dx * self.sin + dz * self.cos) * self.view.scale,
        }
    }

    pub fn at(&self, p: Position) -> Point {
        self.ground(p[0], p[2])
    }

    pub fn world_delta(&self, dx: f64, dy: f64, scale: f64) -> [f64; 2] {
        let x = dx / scale;
        let z = -dy / scale;
        [x * self.cos + z * self.sin, -x * self.sin + z * self.cos]
    }

    pub fn world(&self, x: f64, y: f64) -> [f64; 2] {
        let [dx, dz] = self.world_delta(x - self.view.width / 2.0, y - self.view.height / 2.0, self.view.scale);
        [self.view.cx + dx, self.view.cz + dz]
    }

    pub fn polygon(&self, points: &[[f64; 2]]) -> String {
        points.iter().map(|[x, z]| {
            let point = self.ground(*x, *z);
            format!("{:.1},{:.1}", point.x, point.y)
        }).collect::<Vec<_>>().join(" ")
    }

    pub fn visible(&self, point: &Point, pad: f64) -> bool {
        point.x >= -pad && point.y >= -pad && point.x <= self.view.width + pad && point.y <= self.view.height + pad
    }

    pub fn area(&self, outline: &[[f64; 2]], holes: &[Outline]) -> String {
        std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)).filter(|ring| ring.len() >= 3).map(|ring| {
            let points = ring.iter().map(|[x, z]| {
                let point = self.ground(*x, *z);
                format!("{:.1} {:.1}", point.x, point.y)
            }).collect::<Vec<_>>().join("L");
            format!("M{points}Z")
        }).collect()
    }
}
