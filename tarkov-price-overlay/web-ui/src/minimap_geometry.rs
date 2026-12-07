#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize, serde::Serialize))]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy)]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize))]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy)]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize))]
pub struct Bounds {
    pub position: Point,
    pub size: Size,
}

impl Bounds {
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.position.x && p.x < self.position.x + self.size.width
            && p.y >= self.position.y && p.y < self.position.y + self.size.height
    }
}

#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub struct Monitor {
    position: Point,
    size: Size,
    scale_factor: f64,
    work_area: Option<Bounds>,
}

pub fn snap_to_work_area(window: Bounds, monitors: &[Monitor]) -> Point {
    let center = Point {
        x: window.position.x + window.size.width / 2.0,
        y: window.position.y + window.size.height / 2.0,
    };
    let Some(monitor) = monitors.iter().find(|monitor| Bounds {
        position: monitor.position,
        size: monitor.size,
    }.contains(center)) else {
        return window.position;
    };
    let work_area = monitor.work_area.unwrap_or(Bounds { position: monitor.position, size: monitor.size });
    let scale = if monitor.scale_factor == 0.0 { 1.0 } else { monitor.scale_factor };
    let threshold = (48.0 * scale).round();
    let snap = |value: f64, near: f64, work_span: f64, window_span: f64| {
        let far = near + work_span - window_span;
        if (value - near).abs() <= threshold {
            near
        } else if (value - far).abs() <= threshold {
            far
        } else {
            value
        }
    };
    Point {
        x: snap(window.position.x, work_area.position.x, work_area.size.width, window.size.width),
        y: snap(window.position.y, work_area.position.y, work_area.size.height, window.size.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point { Point { x, y } }
    fn size(width: f64, height: f64) -> Size { Size { width, height } }
    fn window(x: f64, y: f64) -> Bounds { Bounds { position: point(x, y), size: size(300.0, 300.0) } }

    #[test]
    fn uses_monitor_work_areas_and_independent_dpi_scaled_edges() {
        let monitors = [
            Monitor { position: point(0.0, 0.0), size: size(2560.0, 1440.0), scale_factor: 1.25,
                work_area: Some(Bounds { position: point(0.0, 0.0), size: size(2560.0, 1380.0) }) },
            Monitor { position: point(2560.0, 0.0), size: size(1920.0, 1080.0), scale_factor: 1.0, work_area: None },
        ];
        for (x, y, want_x, want_y) in [
            (2220.0, 30.0, 2260.0, 0.0),
            (20.0, 1055.0, 0.0, 1080.0),
            (10.0, 600.0, 0.0, 600.0),
            (1000.0, 600.0, 1000.0, 600.0),
            (59.0, 600.0, 0.0, 600.0),
            (2609.0, 600.0, 2609.0, 600.0),
            (2607.0, 600.0, 2560.0, 600.0),
            (4170.0, 775.0, 4180.0, 780.0),
            (-5000.0, 0.0, -5000.0, 0.0),
        ] {
            assert_eq!(snap_to_work_area(window(x, y), &monitors), point(want_x, want_y));
        }
    }
}
