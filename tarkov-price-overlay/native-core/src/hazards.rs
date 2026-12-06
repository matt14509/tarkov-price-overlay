use std::collections::{BTreeMap, BTreeSet, HashSet};

use image::{GrayImage, Luma};
use imageproc::contours::{find_contours, BorderType};
use imageproc::geometry::{arc_length, contour_area};
use imageproc::point::Point;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::raster::{close, component, count, deepest, dilate, distances, intersect, invert, label, largest, outer, overlap, paint, simplify, square_morph, tenth, union, Grid, Labels, Polygon, Ring};

const MERGE_TYPES: [&str; 2] = ["border", "minefield"];
const AREA_TYPES: [&str; 3] = ["border", "minefield", "zone"];
const MIN_FIT_AREA: usize = 25;
const MIN_BAND_HALF_WIDTH: f64 = 5.0;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    Merge { hazards: Vec<Value>, patches: Value, lang: String },
    Unify { hazards: Vec<Value> },
    Paint { hazards: Vec<Value>, add: Vec<Polygon>, erase: Vec<Polygon> },
    Fit { hazards: Vec<Value>, limits: Vec<Ring> },
    Rim { hazards: Vec<Value>, limits: Vec<Ring>, boxes: Vec<[f64; 4]> },
}

pub fn apply(operation: Operation) -> Result<Vec<Value>, String> {
    match operation {
        Operation::Merge { hazards, patches, lang } => merge(&hazards, &patches, &lang),
        Operation::Unify { hazards } => unify(&hazards),
        Operation::Paint { hazards, add, erase } => overpaint(&hazards, &add, &erase),
        Operation::Fit { hazards, limits } => fit(hazards, &limits),
        Operation::Rim { hazards, limits, boxes } => trim_rim(hazards, &limits, &boxes),
    }
}

struct Feature<'a> {
    index: usize,
    geometry: Polygon,
    details: &'a Value,
}

impl Feature<'_> {
    fn kind(&self) -> &str {
        self.details["type"].as_str().unwrap_or_default()
    }

    fn key(&self) -> &str {
        self.details["k"].as_str().unwrap_or_default()
    }

    fn name(&self) -> &str {
        self.details["name"].as_str().unwrap_or_default()
    }

    fn parts(&self) -> u64 {
        self.details["parts"].as_u64().filter(|&value| value != 0).unwrap_or(1)
    }
}

fn features<'a>(hazards: &'a [Value], kinds: &[&str]) -> Vec<Feature<'a>> {
    hazards.iter().enumerate().filter_map(|(index, details)| {
        if !details["type"].as_str().is_some_and(|kind| kinds.contains(&kind)) {
            return None;
        }
        let outline = serde_json::from_value::<Ring>(details["outline"].clone()).ok()?;
        let holes = serde_json::from_value(details["holes"].clone()).unwrap_or_default();
        (outline.len() >= 3).then_some(Feature { index, geometry: Polygon { outline, holes }, details })
    }).collect()
}

fn elevation<'a, 'b>(members: impl Iterator<Item = &'b Feature<'a>>) -> f64
where
    'a: 'b,
{
    let mut heights: Vec<_> = members.filter_map(|member| member.details["p"][1].as_f64()).collect();
    heights.sort_by(f64::total_cmp);
    heights.get(heights.len() / 2).copied().unwrap_or(0.0)
}

fn dominant_label(labels: &Labels, mask: &GrayImage) -> u32 {
    let mut counts = BTreeMap::<u32, usize>::new();
    for (&id, &inside) in labels.iter().zip(mask.iter()) {
        if id != 0 && inside != 0 {
            *counts.entry(id).or_default() += 1;
        }
    }
    counts.into_iter().max_by_key(|&(id, count)| (count, std::cmp::Reverse(id))).map_or(0, |(id, _)| id)
}

fn groups(ids: impl Iterator<Item = u32>) -> Vec<(u32, Vec<usize>)> {
    let mut groups: Vec<(u32, Vec<usize>)> = Vec::new();
    for (index, id) in ids.enumerate() {
        if let Some((_, members)) = groups.iter_mut().find(|(existing, _)| *existing == id) {
            members.push(index);
        } else {
            groups.push((id, vec![index]));
        }
    }
    groups
}

fn merge(hazards: &[Value], patches: &Value, lang: &str) -> Result<Vec<Value>, String> {
    let areas = features(hazards, &MERGE_TYPES);
    let zones = features(hazards, &["zone"]);
    let changed: HashSet<_> = areas.iter().map(|area| area.index).collect();
    let mut out: Vec<_> = hazards.iter().enumerate().filter(|(index, _)| !changed.contains(index)).map(|(_, item)| item.clone()).collect();
    for kind in MERGE_TYPES {
        let items: Vec<_> = areas.iter().filter(|area| area.kind() == kind).collect();
        if items.is_empty() {
            continue;
        }
        let grid = Grid::bounds(items.iter().copied().chain(zones.iter()).flat_map(|area| &area.geometry.outline), 10.0, false)?;
        let mut mask = grid.empty();
        for item in &items {
            grid.paint(&mut mask, &item.geometry.outline, false, 1);
        }
        let mut zone_mask = grid.empty();
        for zone in &zones {
            grid.paint(&mut zone_mask, &zone.geometry.outline, false, 1);
        }
        let labels = label(&close(&mask, merge_diameter(kind)));
        let ids = items.iter().map(|area| {
            let first = grid.pixel(area.geometry.outline[0], false);
            labels.get_pixel(first.x.clamp(0, grid.width as i32 - 1) as u32, first.y.clamp(0, grid.height as i32 - 1) as u32).0[0]
        });
        for (id, members) in groups(ids) {
            if id == 0 {
                out.extend(members.iter().map(|&index| items[index].details.clone()));
                continue;
            }
            let piece = component(&labels, id);
            if kind == "border" && !zones.is_empty() && overlap(&piece, &zone_mask) * 5 >= count(&piece) {
                continue;
            }
            if members.len() == 1 {
                out.push(items[members[0]].details.clone());
                continue;
            }
            let Some(contour) = largest(&piece) else {
                continue;
            };
            let key = format!("mz:{kind}:{}", members.iter().map(|&index| items[index].key()).min().unwrap_or_default());
            let patch = &patches[&key];
            if patch["hide"].as_bool().unwrap_or_default() {
                continue;
            }
            let outline = serde_json::from_value::<Ring>(patch["outline"].clone()).map(|ring| ring.into_iter().map(|pos| pos.map(tenth)).collect()).unwrap_or_else(|_| grid.outline(&simplify(&contour.points, 1.5)));
            let patched_name = patch["label"].as_str().filter(|value| !value.is_empty() && lang == "ko");
            let name: String = patched_name.map(|value| value.chars().take(60).collect()).unwrap_or_else(|| items[members[0]].name().to_owned());
            let pos = grid.position(deepest(&piece));
            let y = tenth(elevation(members.iter().map(|&index| items[index])));
            out.push(json!({"name": name, "type": kind, "outline": outline, "k": key, "parts": members.len(), "p": [pos[0], y, pos[1]]}));
        }
    }
    Ok(out)
}

fn merge_diameter(kind: &str) -> u32 {
    if kind == "border" { 25 } else { 9 }
}

fn unify(hazards: &[Value]) -> Result<Vec<Value>, String> {
    let areas = features(hazards, &AREA_TYPES);
    if areas.len() < 2 {
        return Ok(hazards.to_vec());
    }
    let grid = Grid::bounds(areas.iter().flat_map(|area| &area.geometry.outline), 10.0, false)?;
    let masks: Vec<_> = areas.iter().map(|area| grid.ring(&area.geometry.outline, false)).collect();
    let mut all = grid.empty();
    for mask in &masks {
        union(&mut all, mask);
    }
    let labels = label(&dilate(&all, 5));
    let mut replaced = HashSet::new();
    let mut added = Vec::new();
    for (id, mut members) in groups(masks.iter().map(|mask| dominant_label(&labels, mask))) {
        if id == 0 || members.len() < 2 {
            continue;
        }
        let mut combined = grid.empty();
        for &index in &members {
            union(&mut combined, &masks[index]);
        }
        let piece = close(&combined, 5);
        let Some(contour) = largest(&piece) else {
            continue;
        };
        let outline = grid.outline(&simplify(&contour.points, 1.5));
        if outline.len() < 3 {
            continue;
        }
        let kinds: BTreeSet<_> = members.iter().flat_map(|&index| std::iter::once(areas[index].kind()).chain(areas[index].details["kinds"].as_array().into_iter().flatten().filter_map(Value::as_str))).collect();
        let kind = ["minefield", "border", "zone"].into_iter().find(|kind| kinds.contains(kind)).unwrap_or("zone");
        members.sort_by_cached_key(|&index| std::cmp::Reverse(count(&masks[index])));
        let name = members.iter().map(|&index| &areas[index]).find(|area| area.kind() == kind && !area.name().is_empty()).map_or("", Feature::name);
        let base_key = members.iter().map(|&index| areas[index].key()).min().unwrap_or_default();
        let parts: u64 = members.iter().map(|&index| areas[index].parts()).sum();
        let pos = grid.position(deepest(&piece));
        let y = tenth(elevation(members.iter().map(|&index| &areas[index])));
        added.push(json!({"name": name, "type": kind, "outline": outline, "k": format!("mu:{base_key}"), "parts": parts, "kinds": kinds, "p": [pos[0], y, pos[1]]}));
        replaced.extend(members.iter().map(|&index| areas[index].index));
    }
    Ok(retain(hazards, &replaced).chain(added).collect())
}

fn retain<'a>(hazards: &'a [Value], replaced: &'a HashSet<usize>) -> impl Iterator<Item = Value> + 'a {
    hazards.iter().enumerate().filter(|(index, _)| !replaced.contains(index)).map(|(_, item)| item.clone())
}

pub fn paint_deltas(hazards: &[Value], grid: Grid, mask: &GrayImage) -> Value {
    let polygons: Vec<_> = features(hazards, &AREA_TYPES).into_iter().map(|area| area.geometry).collect();
    let old = grid.polygons(&polygons);
    let delta = |addition: bool| {
        let difference = GrayImage::from_fn(grid.width, grid.height, |x, y| {
            let prior = old.get_pixel(x, y).0[0] != 0;
            let current = mask.get_pixel(x, y).0[0] != 0;
            Luma([u8::from(if addition { current && !prior } else { prior && !current })])
        });
        let opened = square_morph(&square_morph(&difference, 2, false), 2, true);
        grid.areas(&opened, 4.0).into_iter().map(|area| json!({"outline": area.outline, "holes": area.holes})).collect::<Vec<_>>()
    };
    json!({"add": delta(true), "erase": delta(false)})
}

fn overpaint(hazards: &[Value], add: &[Polygon], erase: &[Polygon]) -> Result<Vec<Value>, String> {
    if add.is_empty() && erase.is_empty() {
        return Ok(hazards.to_vec());
    }
    let areas = features(hazards, &AREA_TYPES);
    let grid = Grid::bounds(areas.iter().map(|area| &area.geometry).chain(add).chain(erase).flat_map(|polygon| &polygon.outline), 5.0, true)?;
    let mut combined = grid.polygons(add);
    let eraser = grid.polygons(erase);
    let mut touching = square_morph(&combined, 3, true);
    union(&mut touching, &eraser);
    let mut found = Vec::new();
    for area in &areas {
        let mask = grid.polygons(std::slice::from_ref(&area.geometry));
        if overlap(&mask, &touching) > 0 {
            union(&mut combined, &mask);
            found.push(area);
        }
    }
    intersect(&mut combined, &invert(&eraser));
    let source: Vec<_> = if found.is_empty() { areas.iter().collect() } else { found.clone() };
    let name = source.iter().find(|area| area.kind() == "minefield" && !area.name().is_empty()).or_else(|| source.iter().find(|area| !area.name().is_empty())).map_or("", |area| area.name());
    let kind = if found.is_empty() || found.iter().any(|area| area.kind() == "minefield" || area.details["kinds"].as_array().is_some_and(|kinds| kinds.iter().any(|kind| kind == "minefield"))) { "minefield" } else { found[0].kind() };
    let y = elevation(source.into_iter());
    let changed: HashSet<_> = found.iter().map(|area| area.index).collect();
    let rebuilt = grid.areas(&combined, 12.0).into_iter().enumerate().map(|(index, area)| {
        let mut feature = json!({"name": name, "type": kind, "outline": area.outline, "holes": area.holes, "k": format!("paint:{index}"), "paint": true, "p": [area.at[0], y, area.at[1]]});
        if area.area < 300 {
            feature["nomark"] = json!(true);
        }
        feature
    });
    Ok(retain(hazards, &changed).chain(rebuilt).collect())
}

fn fit(hazards: Vec<Value>, limits: &[Ring]) -> Result<Vec<Value>, String> {
    let areas = features(&hazards, &MERGE_TYPES);
    if areas.is_empty() || limits.is_empty() {
        return Ok(hazards);
    }
    let grid = Grid::bounds(limits.iter().flatten(), 10.0, false)?;
    let land = grid.even_odd_rings(limits);
    let mut fitted: Vec<Option<Value>> = hazards.iter().cloned().map(Some).collect();
    for area in areas {
        fitted[area.index] = fit_area(&area, grid, &land)?;
    }
    Ok(rejoin_fitted(fitted.into_iter().flatten().collect(), grid, &land))
}

fn fit_area(area: &Feature<'_>, grid: Grid, land: &GrayImage) -> Result<Option<Value>, String> {
    let gap: u32 = if area.kind() == "border" { 40 } else { 30 };
    let relative: Ring = area.geometry.outline.iter().map(|position| [position[0] - grid.origin[0], position[1] - grid.origin[1]]).collect();
    let window = Grid::bounds(relative.iter(), f64::from(gap + 4), true)?;
    let offset = window.origin.map(|coordinate| coordinate as i32);
    let win_land = GrayImage::from_fn(window.width, window.height, |x, y| {
        let land_x = offset[0] + x as i32;
        let land_y = offset[1] + y as i32;
        if land_x < 0 || land_y < 0 || land_x >= land.width() as i32 || land_y >= land.height() as i32 {
            Luma([0])
        } else {
            *land.get_pixel(land_x as u32, land_y as u32)
        }
    });
    let mask = window.ring(&relative, true);
    let mut core = mask.clone();
    intersect(&mut core, &win_land);
    let near = dilate(&mask, 2 * gap + 1);
    let outside = invert(&win_land);
    if overlap(&near, &outside) == 0 {
        return Ok(Some(area.details.clone()));
    }
    let core_area = count(&core);
    let clipped = (core_area as f64) < 0.95 * count(&mask) as f64;
    let mut region = if core_area >= MIN_FIT_AREA {
        let mut joined = mask;
        union(&mut joined, &outside);
        let mut joined = close(&joined, gap | 1);
        intersect(&mut joined, &win_land);
        intersect(&mut joined, &near);
        let labels = label(&joined);
        let keep: HashSet<_> = labels.iter().zip(core.iter()).filter_map(|(&id, &inside)| (inside != 0 && id != 0).then_some(id)).collect();
        GrayImage::from_fn(window.width, window.height, |x, y| Luma([u8::from(keep.contains(&labels.get_pixel(x, y).0[0]))]))
    } else {
        let edge_distance = distances(&win_land);
        let mask_distance = distances(&invert(&mask));
        let reach = mask_distance.iter().zip(win_land.iter()).filter_map(|(&distance, &inside)| (inside != 0).then_some(distance)).min_by(f64::total_cmp).map_or(0.0, |minimum| minimum.sqrt() + 2.0 * MIN_BAND_HALF_WIDTH);
        let region = GrayImage::from_fn(window.width, window.height, |x, y| Luma([u8::from(win_land.get_pixel(x, y).0[0] != 0 && mask_distance.get_pixel(x, y).0[0] <= reach * reach && edge_distance.get_pixel(x, y).0[0].sqrt() <= 2.0 * MIN_BAND_HALF_WIDTH)]));
        if count(&region) < MIN_FIT_AREA {
            return Ok(None);
        }
        region
    };
    let mut contour = largest(&region);
    if let Some(border) = contour.as_ref() {
        let half_width = contour_area(&border.points) / arc_length(&border.points, true).max(1.0);
        if clipped && half_width < MIN_BAND_HALF_WIDTH {
            let diameter = (2.0 * (2.0 * (MIN_BAND_HALF_WIDTH - half_width) + 1.0)) as u32 | 1;
            region = dilate(&region, diameter);
            intersect(&mut region, &win_land);
            contour = largest(&region);
        }
    }
    let Some(points) = contour.map(|border| simplify(&border.points, 1.0)).filter(|points| points.len() >= 3) else {
        return Ok(Some(area.details.clone()));
    };
    let mut filled = window.empty();
    paint(&mut filled, &points, 1);
    let world = Grid::new([window.origin[0] + grid.origin[0], window.origin[1] + grid.origin[1]], window.width, window.height)?;
    let pos = world.position(deepest(&filled));
    let mut result = area.details.clone();
    result["outline"] = json!(world.outline(&points));
    result["p"] = json!([pos[0], elevation(std::iter::once(area)), pos[1]]);
    Ok(Some(result))
}

fn rejoin_fitted(mut hazards: Vec<Value>, grid: Grid, land: &GrayImage) -> Vec<Value> {
    for kind in MERGE_TYPES {
        let items = features(&hazards, &[kind]);
        if items.len() < 2 {
            continue;
        }
        let masks: Vec<_> = items.iter().map(|area| grid.ring(&area.geometry.outline, true)).collect();
        let mut all = grid.empty();
        for mask in &masks {
            union(&mut all, mask);
        }
        let mut allowed = land.clone();
        union(&mut allowed, &all);
        let mut joined = close(&all, merge_diameter(kind));
        intersect(&mut joined, &allowed);
        let labels = label(&joined);
        let mut changed = HashSet::new();
        let mut added = Vec::new();
        let prefix = format!("mz:{kind}:");
        for (id, members) in groups(masks.iter().map(|mask| dominant_label(&labels, mask))) {
            if id == 0 || members.len() < 2 {
                continue;
            }
            let piece = component(&labels, id);
            let Some(points) = largest(&piece).map(|border| simplify(&border.points, 1.0)).filter(|points| points.len() >= 3) else {
                continue;
            };
            let mut filled = grid.empty();
            paint(&mut filled, &points, 1);
            let base = members.iter().map(|&index| items[index].key().strip_prefix(&prefix).unwrap_or(items[index].key())).min().unwrap_or_default();
            let parts: u64 = members.iter().map(|&index| items[index].parts()).sum();
            let pos = grid.position(deepest(&filled));
            let y = tenth(elevation(members.iter().map(|&index| &items[index])));
            added.push(json!({"name": items[members[0]].name(), "type": kind, "k": format!("{prefix}{base}"), "parts": parts, "outline": grid.outline(&points), "p": [pos[0], y, pos[1]]}));
            changed.extend(members.iter().map(|&index| items[index].index));
        }
        hazards = retain(&hazards, &changed).chain(added).collect();
    }
    hazards
}

fn trim_rim(hazards: Vec<Value>, limits: &[Ring], boxes: &[[f64; 4]]) -> Result<Vec<Value>, String> {
    if boxes.is_empty() || limits.is_empty() {
        return Ok(hazards);
    }
    let areas = features(&hazards, &MERGE_TYPES);
    let grid = Grid::bounds(limits.iter().flatten(), 10.0, false)?;
    let land = grid.even_odd_rings(limits);
    let mut solid = grid.empty();
    for border in outer(&land) {
        paint(&mut solid, &border.points, 1);
    }
    let dist = distances(&solid);
    let rim = GrayImage::from_fn(grid.width, grid.height, |x, y| Luma([u8::from(solid.get_pixel(x, y).0[0] != 0 && dist.get_pixel(x, y).0[0] <= 100.0)]));
    let mut by_index = areas.into_iter().peekable();
    let mut out = Vec::new();
    for (index, original) in hazards.iter().enumerate() {
        let Some(area) = by_index.next_if(|area| area.index == index) else {
            out.push(original.clone());
            continue;
        };
        let mask = grid.ring(&area.geometry.outline, true);
        let bounds: Vec<_> = boxes.iter().filter_map(|&[x0, y0, x1, y1]| {
            let start = grid.pixel([x0, y0], false);
            let end = grid.pixel([x1, y1], false);
            let x0 = start.x.max(0) as u32;
            let y0 = start.y.max(0) as u32;
            let x1 = end.x.saturating_add(1).clamp(0, grid.width as i32) as u32;
            let y1 = end.y.saturating_add(1).clamp(0, grid.height as i32) as u32;
            (y0..y1).any(|y| (x0..x1).any(|x| mask.get_pixel(x, y).0[0] != 0)).then_some([x0, y0, x1, y1])
        }).collect();
        if bounds.is_empty() {
            out.push(original.clone());
            continue;
        }
        let nearby = dilate(&mask, 21);
        let mut narrow = mask;
        for [x0, y0, x1, y1] in bounds {
            for y in y0..y1 {
                for x in x0..x1 {
                    narrow.put_pixel(x, y, Luma([nearby.get_pixel(x, y).0[0] & rim.get_pixel(x, y).0[0]]));
                }
            }
        }
        let mut narrow = dilate(&crate::raster::erode(&narrow, 3), 3);
        for hole in find_contours::<i32>(&narrow).into_iter().filter(|border| border.border_type == BorderType::Hole) {
            let Some(center) = polygon_center(&hole.points) else {
                continue;
            };
            let row = center.y.clamp(0, grid.height as i32 - 1) as u32;
            let mut column = center.x.clamp(0, grid.width as i32 - 1) as u32;
            while column < grid.width && narrow.get_pixel(column, row).0[0] == 0 {
                column += 1;
            }
            while column < grid.width && narrow.get_pixel(column, row).0[0] != 0 {
                narrow.put_pixel(column, row, Luma([0]));
                narrow.put_pixel(column, row.saturating_sub(1), Luma([0]));
                column += 1;
            }
        }
        let mut contours = outer(&narrow);
        contours.retain(|border| contour_area(&border.points) >= MIN_FIT_AREA as f64);
        contours.sort_by(|first, second| contour_area(&second.points).total_cmp(&contour_area(&first.points)));
        for (part, border) in contours.into_iter().enumerate() {
            let outline = grid.outline(&simplify(&border.points, 1.0));
            if outline.len() < 3 {
                continue;
            }
            let mut piece = grid.empty();
            paint(&mut piece, &border.points, 1);
            intersect(&mut piece, &narrow);
            let pos = grid.position(deepest(&piece));
            let mut result = original.clone();
            result["outline"] = json!(outline);
            result["p"] = json!([pos[0], elevation(std::iter::once(&area)), pos[1]]);
            result["k"] = if part == 0 { json!(area.key()) } else { json!(format!("{}#r{part}", area.key())) };
            if part != 0 {
                result["nomark"] = json!(true);
            }
            out.push(result);
        }
    }
    Ok(out)
}

fn polygon_center(points: &[Point<i32>]) -> Option<Point<i32>> {
    let mut twice_area = 0.0;
    let mut x = 0.0;
    let mut y = 0.0;
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let cross = f64::from(a.x) * f64::from(b.y) - f64::from(b.x) * f64::from(a.y);
        twice_area += cross;
        x += (f64::from(a.x) + f64::from(b.x)) * cross;
        y += (f64::from(a.y) + f64::from(b.y)) * cross;
    }
    (twice_area != 0.0).then(|| Point::new((x / (3.0 * twice_area)) as i32, (y / (3.0 * twice_area)) as i32))
}
