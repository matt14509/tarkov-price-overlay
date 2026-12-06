use image::{GrayImage, ImageBuffer, Luma};
use imageproc::contours::{find_contours, BorderType, Contour};
use imageproc::distance_transform::euclidean_squared_distance_transform;
use imageproc::drawing::{draw_line_segment_mut, draw_polygon_mut};
use imageproc::geometry::{approximate_polygon_dp, contour_area};
use imageproc::point::Point;
use imageproc::region_labelling::{connected_components, Connectivity};
use serde::{Deserialize, Serialize};

pub type Position = [f64; 2];
pub type Ring = Vec<Position>;
pub type Labels = ImageBuffer<Luma<u32>, Vec<u32>>;
pub type Distances = ImageBuffer<Luma<f64>, Vec<f64>>;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Polygon {
    #[serde(default)]
    pub outline: Ring,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Ring>,
}

#[derive(Debug, Serialize)]
pub struct Area {
    pub outline: Ring,
    pub holes: Vec<Ring>,
    pub at: Position,
    pub area: usize,
}

#[derive(Clone, Copy)]
pub struct Grid {
    pub origin: Position,
    pub width: u32,
    pub height: u32,
}

impl Grid {
    pub fn new(origin: Position, width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 16_000_000 || !origin.into_iter().all(f64::is_finite) {
            return Err("invalid map raster dimensions".into());
        }
        Ok(Self { origin, width, height })
    }

    pub fn bounds<'a>(points: impl Iterator<Item = &'a Position>, padding: f64, rounded_origin: bool) -> Result<Self, String> {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for point in points {
            if !point.iter().all(|coordinate| coordinate.is_finite()) {
                return Err("non-finite map coordinates".into());
            }
            for axis in 0..2 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        if rounded_origin {
            min = min.map(f64::floor);
            max = max.map(f64::ceil);
        }
        Self::new([min[0] - padding, min[1] - padding], ((max[0] - min[0] + 2.0 * padding) as u32).saturating_add(1), ((max[1] - min[1] + 2.0 * padding) as u32).saturating_add(1))
    }

    pub fn empty(self) -> GrayImage {
        GrayImage::new(self.width, self.height)
    }

    pub fn pixel(self, pos: Position, round: bool) -> Point<i32> {
        let x = pos[0] - self.origin[0];
        let y = pos[1] - self.origin[1];
        if round {
            Point::new(x.round_ties_even() as i32, y.round_ties_even() as i32)
        } else {
            Point::new(x as i32, y as i32)
        }
    }

    pub fn position(self, pixel: Point<i32>) -> Position {
        [tenth(self.origin[0] + f64::from(pixel.x)), tenth(self.origin[1] + f64::from(pixel.y))]
    }

    pub fn outline(self, pixels: &[Point<i32>]) -> Ring {
        pixels.iter().map(|&point| self.position(point)).collect()
    }

    pub fn paint(self, mask: &mut GrayImage, ring: &[Position], round: bool, fill: u8) {
        let pixels: Vec<_> = ring.iter().map(|&position| self.pixel(position, round)).collect();
        paint(mask, &pixels, fill);
    }

    pub fn ring(self, ring: &[Position], round: bool) -> GrayImage {
        let mut mask = self.empty();
        self.paint(&mut mask, ring, round, 1);
        mask
    }

    pub fn polygons(self, polygons: &[Polygon]) -> GrayImage {
        let mut mask = self.empty();
        for polygon in polygons {
            let mut piece = self.ring(&polygon.outline, true);
            for hole in &polygon.holes {
                self.paint(&mut piece, hole, true, 0);
                let border: Vec<_> = hole.iter().map(|&p| self.pixel(p, true)).collect();
                for (start, end) in border.iter().zip(border.iter().cycle().skip(1)) {
                    draw_line_segment_mut(&mut piece, (start.x as f32, start.y as f32), (end.x as f32, end.y as f32), Luma([1]));
                }
            }
            union(&mut mask, &piece);
        }
        mask
    }

    pub fn even_odd_rings(self, rings: &[Ring]) -> GrayImage {
        let mut mask = self.empty();
        for ring in rings {
            let filled = self.ring(ring, true);
            for (value, parity) in mask.iter_mut().zip(filled.iter()) {
                *value ^= *parity;
            }
        }
        for ring in rings {
            let border: Vec<_> = ring.iter().map(|&position| self.pixel(position, true)).collect();
            for (start, end) in border.iter().zip(border.iter().cycle().skip(1)) {
                draw_line_segment_mut(&mut mask, (start.x as f32, start.y as f32), (end.x as f32, end.y as f32), Luma([1]));
            }
        }
        mask
    }

    pub fn areas(self, mask: &GrayImage, min_area: f64) -> Vec<Area> {
        let contours = find_contours::<i32>(mask);
        let labels = label(mask);
        let mut areas = Vec::new();
        for (index, contour) in contours.iter().enumerate() {
            if contour.border_type != BorderType::Outer || contour_area(&contour.points) < min_area {
                continue;
            }
            let outline = self.outline(&simplify(&contour.points, 0.7));
            if outline.len() < 3 {
                continue;
            }
            let holes = contours.iter().filter(|hole| hole.border_type == BorderType::Hole && hole.parent == Some(index) && contour_area(&hole.points) >= min_area).map(|hole| self.outline(&simplify(&hole.points, 0.7))).filter(|ring| ring.len() >= 3).collect();
            let first = contour.points[0];
            let piece = component(&labels, labels.get_pixel(first.x as u32, first.y as u32).0[0]);
            areas.push(Area { outline, holes, at: self.position(deepest(&piece)), area: count(&piece) });
        }
        areas.sort_by_key(|area| std::cmp::Reverse(area.area));
        areas
    }
}

pub fn tenth(value: f64) -> f64 {
    (value * 10.0).round_ties_even() / 10.0
}

pub fn paint(mask: &mut GrayImage, points: &[Point<i32>], fill: u8) {
    let points = if points.len() > 1 && points.first() == points.last() { &points[..points.len() - 1] } else { points };
    if points.len() >= 3 {
        draw_polygon_mut(mask, points, Luma([fill]));
    }
}

pub fn simplify(points: &[Point<i32>], tolerance: f64) -> Vec<Point<i32>> {
    let mut result = approximate_polygon_dp(points, tolerance, true);
    if result.len() > 1 && result.first() == result.last() {
        result.pop();
    }
    result
}

pub fn outer(mask: &GrayImage) -> Vec<Contour<i32>> {
    find_contours(mask).into_iter().filter(|contour| contour.border_type == BorderType::Outer && contour.parent.is_none()).collect()
}

pub fn largest(mask: &GrayImage) -> Option<Contour<i32>> {
    outer(mask).into_iter().max_by(|first, second| contour_area(&first.points).total_cmp(&contour_area(&second.points)))
}

pub fn label(mask: &GrayImage) -> Labels {
    connected_components(mask, Connectivity::Eight, Luma([0]))
}

pub fn component(labels: &Labels, id: u32) -> GrayImage {
    GrayImage::from_fn(labels.width(), labels.height(), |x, y| Luma([u8::from(labels.get_pixel(x, y).0[0] == id)]))
}

pub fn deepest(mask: &GrayImage) -> Point<i32> {
    let distances = distances(mask);
    let (index, _) = distances.as_raw().iter().enumerate().fold((0, -1.0), |best, (index, &distance)| {
        if distance > best.1 {
            (index, distance)
        } else {
            best
        }
    });
    Point::new((index % mask.width() as usize) as i32, (index / mask.width() as usize) as i32)
}

pub fn invert(mask: &GrayImage) -> GrayImage {
    GrayImage::from_fn(mask.width(), mask.height(), |x, y| Luma([1 - mask.get_pixel(x, y).0[0]]))
}

pub fn distances(mask: &GrayImage) -> Distances {
    euclidean_squared_distance_transform(&invert(mask))
}

pub fn union(left: &mut GrayImage, right: &GrayImage) {
    for (value, other) in left.iter_mut().zip(right.iter()) {
        *value |= *other;
    }
}

pub fn intersect(left: &mut GrayImage, right: &GrayImage) {
    for (value, other) in left.iter_mut().zip(right.iter()) {
        *value &= *other;
    }
}

pub fn overlap(left: &GrayImage, right: &GrayImage) -> usize {
    left.iter().zip(right.iter()).filter(|(&value, &other)| value != 0 && other != 0).count()
}

pub fn count(mask: &GrayImage) -> usize {
    mask.iter().filter(|&&value| value != 0).count()
}

pub fn dilate(mask: &GrayImage, diameter: u32) -> GrayImage {
    let radius = f64::from(diameter / 2);
    let dist = distances(&invert(mask));
    GrayImage::from_fn(mask.width(), mask.height(), |x, y| Luma([u8::from(dist.get_pixel(x, y).0[0] <= radius * radius)]))
}

pub fn erode(mask: &GrayImage, diameter: u32) -> GrayImage {
    invert(&dilate(&invert(mask), diameter))
}

pub fn close(mask: &GrayImage, diameter: u32) -> GrayImage {
    erode(&dilate(mask, diameter), diameter)
}

pub fn square_morph(mask: &GrayImage, side: u32, expand: bool) -> GrayImage {
    let anchor = i64::from(side / 2);
    GrayImage::from_fn(mask.width(), mask.height(), |x, y| {
        let mut value = !expand;
        for dy in 0..i64::from(side) {
            for dx in 0..i64::from(side) {
                let x = x as i64 + dx - anchor;
                let y = y as i64 + dy - anchor;
                if x < 0 || y < 0 || x >= i64::from(mask.width()) || y >= i64::from(mask.height()) {
                    continue;
                }
                let active = mask.get_pixel(x as u32, y as u32).0[0] != 0;
                if expand {
                    value |= active;
                } else {
                    value &= active;
                }
            }
        }
        Luma([u8::from(value)])
    })
}
