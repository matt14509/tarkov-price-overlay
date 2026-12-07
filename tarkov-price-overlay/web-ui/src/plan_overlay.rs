use std::collections::HashSet;

use serde::Deserialize;
use yew::prelude::*;

use crate::panels::Props;

#[derive(Clone, PartialEq, Deserialize)]
struct Point {
    x: f64,
    y: f64,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Route {
    points: Vec<Point>,
    done: HashSet<usize>,
    me: Option<Point>,
    exit: Option<Point>,
    hazards: Vec<usize>,
}

#[function_component]
pub fn PlanOverlay(props: &Props<Route>) -> Html {
    let route = &props.data;
    let next = route.points.iter().enumerate().find(|(index, _)| !route.done.contains(index)).map(|(index, _)| index);
    let at = |index| route.points.get(index).or(if index == route.points.len() { route.exit.as_ref() } else { None });
    html! {
        <g class="radar-plan" style="pointer-events: none">
            if route.points.len() > 1 {
                <polyline points={route.points.iter().map(|point| format!("{},{}", point.x, point.y)).collect::<Vec<_>>().join(" ")}
                    fill="none" stroke="#40e0d0" stroke-width="1.6" stroke-opacity="0.75" stroke-linejoin="round" />
            }
            if let Some((last, exit)) = route.points.last().zip(route.exit.as_ref()) {
                <line x1={last.x.to_string()} y1={last.y.to_string()} x2={exit.x.to_string()} y2={exit.y.to_string()} stroke="#7dff9a" stroke-width="1.5" stroke-dasharray="6 4" />
            }
            {for route.hazards.iter().filter_map(|&index| {
                let (from, to) = at(index).zip(at(index.saturating_add(1)))?;
                Some(html! { <line key={format!("w{index}")} x1={from.x.to_string()} y1={from.y.to_string()} x2={to.x.to_string()} y2={to.y.to_string()} stroke="#ff5a4d" stroke-width="2.6" stroke-opacity="0.9" /> })
            })}
            if let Some((me, next_point)) = route.me.as_ref().zip(next.and_then(|index| route.points.get(index))) {
                <line x1={me.x.to_string()} y1={me.y.to_string()} x2={next_point.x.to_string()} y2={next_point.y.to_string()} stroke="#40e0d0" stroke-width="1.4" stroke-dasharray="5 4" />
            }
            {for route.points.iter().enumerate().map(|(index, point)| {
                let is_next = next == Some(index);
                html! {
                    <g key={index} opacity={if route.done.contains(&index) { "0.35" } else { "1" }}>
                        <circle cx={point.x.to_string()} cy={point.y.to_string()} r={if is_next { "9" } else { "7.5" }}
                            fill={if is_next { "#40e0d0" } else { "#0d2a2a" }} stroke="#40e0d0" stroke-width="1.4" />
                        <text x={point.x.to_string()} y={(point.y + 3.6).to_string()} text-anchor="middle" font-size="10" font-weight="700"
                            fill={if is_next { "#062020" } else { "#bff5ee" }}>{ index + 1 }</text>
                    </g>
                }
            })}
            if let Some(exit) = &route.exit {
                <circle cx={exit.x.to_string()} cy={exit.y.to_string()} r="11" fill="none" stroke="#7dff9a" stroke-width="1.8" stroke-dasharray="3 2" />
            }
        </g>
    }
}
