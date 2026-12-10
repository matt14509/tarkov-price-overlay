use serde::Serialize;

const DARK_MAX: u8 = 32;
const TOOLTIP_BRIGHT: u8 = 110;
const LABEL_BRIGHT: u8 = 150;

#[derive(Clone, Copy, Serialize)]
struct Rect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

impl Rect {
    fn right(self) -> usize {
        self.x + self.w
    }

    fn bottom(self) -> usize {
        self.y + self.h
    }

    fn area(self) -> usize {
        self.w * self.h
    }

    fn touches(self, image: &Image) -> bool {
        self.x == 0 || self.y == 0 || self.right() == image.width || self.bottom() == image.height
    }
}

#[derive(Serialize)]
pub struct Panel {
    #[serde(flatten)]
    rect: Rect,
    bright: f64,
    touches: bool,
    border: usize,
}

#[derive(Serialize)]
pub struct Candidate {
    #[serde(flatten)]
    rect: Rect,
    dist: f64,
}

impl Candidate {
    pub fn bounds(&self) -> (u32, u32, u32, u32) {
        let Rect { x, y, w, h } = self.rect;
        (x as u32, y as u32, w as u32, h as u32)
    }
}

pub struct Image {
    width: usize,
    height: usize,
    gray: Vec<u8>,
    red: Option<Vec<bool>>,
}

impl Image {
    pub fn from_bgr(pixels: &[u8], width: usize, height: usize, channels: usize, red_mask: bool) -> Self {
        if channels == 1 {
            return Self { width, height, gray: pixels.to_vec(), red: None };
        }
        let mut gray = Vec::with_capacity(width * height);
        let mut red = red_mask.then(|| Vec::with_capacity(width * height));
        for pixel in pixels.chunks_exact(channels) {
            let (blue, green, value) = (u32::from(pixel[0]), u32::from(pixel[1]), u32::from(pixel[2]));
            gray.push(((1868 * blue + 9617 * green + 4899 * value + 8192) >> 14) as u8);
            if let Some(red) = &mut red {
                red.push((32..=170).contains(&value) && value >= green + 12 && value >= blue + 12);
            }
        }
        Self { width, height, gray, red }
    }

    pub fn find_panel(&self, need_border: bool) -> Option<Panel> {
        let min_height = 10.max((self.height as f64 * 0.14) as usize);
        let min_width = 28.max((self.width as f64 * 0.07) as usize);
        let bright_min = if need_border { 0.015 } else { 0.01 };
        let brightest = if need_border { TOOLTIP_BRIGHT } else { LABEL_BRIGHT };
        let maximum_dark_median = if need_border { 6.0 } else { 10.0 };
        let mut best: Option<Panel> = None;
        for (rect, area) in self.components(self.dark_mask()) {
            if rect.h < min_height || rect.w < min_width || area as f64 / (rect.area() as f64) < 0.55 {
                continue;
            }
            let touches = rect.touches(self);
            let squarish = !touches && (rect.w as f64) < 1.6 * rect.h as f64;
            if squarish && (!need_border || (rect.w as f64) < 0.9 * rect.h as f64) {
                continue;
            }
            let (bright, dark_median) = self.brightness(rect, brightest);
            if !(bright_min..=0.45).contains(&bright) || dark_median > maximum_dark_median {
                continue;
            }
            let border = self.border_sides(rect, false);
            if need_border && border < if squarish { 3 } else { 1 } {
                continue;
            }
            if best.as_ref().is_none_or(|panel| rect.area() > panel.rect.area()) {
                best = Some(Panel { rect, bright: (bright * 1000.0).round() / 1000.0, touches, border });
            }
        }
        best
    }

    pub fn find_near(&self, screen_height: i32, cursor_x: i32, cursor_y: i32) -> Vec<Candidate> {
        let scale = f64::from(screen_height) / 1440.0;
        let mut found = Vec::new();
        for (rect, area) in self.components(self.dark_mask()) {
            let w = rect.w as f64;
            let h = rect.h as f64;
            if !(24.0 * scale..=130.0 * scale).contains(&h) || !(60.0 * scale..=1400.0 * scale).contains(&w) || w < 1.6 * h || rect.touches(self) || area as f64 / (rect.area() as f64) < 0.55 {
                continue;
            }
            let gap_x = (rect.x as f64 - f64::from(cursor_x)).max(f64::from(cursor_x) - rect.right() as f64).max(0.0);
            let gap_y = (rect.y as f64 - f64::from(cursor_y)).max(f64::from(cursor_y) - rect.bottom() as f64).max(0.0);
            let dist = gap_x.hypot(gap_y);
            if dist > 220.0 * scale {
                continue;
            }
            let (bright, dark_median) = self.brightness(rect, TOOLTIP_BRIGHT);
            if (0.015..=0.45).contains(&bright) && dark_median <= 6.0 && self.border_sides(rect, true) >= 3 {
                found.push(Candidate { rect, dist });
            }
        }
        found.sort_by(|first, second| first.dist.total_cmp(&second.dist));
        found
    }

    pub fn has_nospace_banner(&mut self) -> bool {
        let Some(mask) = self.red.take() else {
            return false;
        };
        let min_width = 36.max((self.width as f64 * 0.05) as usize);
        let max_height = 64.max((self.height as f64 * 0.45) as usize);
        for (rect, area) in self.components(mask) {
            if rect.h < 9 || rect.h > max_height || rect.w < min_width || (rect.w as f64) < 1.8 * rect.h as f64 || area as f64 / (rect.area() as f64) < 0.5 {
                continue;
            }
            if (0.03..=0.45).contains(&self.brightness(rect, TOOLTIP_BRIGHT).0) {
                return true;
            }
        }
        false
    }

    fn dark_mask(&self) -> Vec<bool> {
        self.gray.iter().map(|&pixel| pixel < DARK_MAX).collect()
    }

    fn components(&self, mut mask: Vec<bool>) -> Vec<(Rect, usize)> {
        let mut queue = Vec::new();
        let mut result = Vec::new();
        for index in 0..mask.len() {
            if !mask[index] {
                continue;
            }
            let mut left = index % self.width;
            let mut top = index / self.width;
            let mut right = left + 1;
            let mut bottom = top + 1;
            let mut area = 0;
            mask[index] = false;
            queue.push(index);
            while let Some(index) = queue.pop() {
                let x = index % self.width;
                let y = index / self.width;
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = bottom.max(y + 1);
                area += 1;
                for row in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
                    for column in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                        let neighbor = row * self.width + column;
                        if mask[neighbor] {
                            mask[neighbor] = false;
                            queue.push(neighbor);
                        }
                    }
                }
            }
            result.push((Rect { x: left, y: top, w: right - left, h: bottom - top }, area));
        }
        result
    }

    fn brightness(&self, rect: Rect, threshold: u8) -> (f64, f64) {
        let mut dark = [0; DARK_MAX as usize];
        let mut bright = 0;
        for y in rect.y..rect.bottom() {
            for &value in &self.gray[y * self.width + rect.x..y * self.width + rect.right()] {
                if value < DARK_MAX {
                    dark[value as usize] += 1;
                } else if value > threshold {
                    bright += 1;
                }
            }
        }
        (bright as f64 / rect.area() as f64, median(&dark))
    }

    fn border_sides(&self, rect: Rect, wide_scan: bool) -> usize {
        let depth = if wide_scan { 3 } else { 1 };
        let horizontal = |y: usize| self.gray[y * self.width + rect.x..y * self.width + rect.right()].iter().copied();
        let vertical = |x: usize| (rect.y..rect.bottom()).map(move |y| self.gray[y * self.width + x]);
        let top = (1..=depth).any(|gap| rect.y.checked_sub(gap).is_some_and(|y| border_line(horizontal(y), wide_scan)));
        let bottom = (0..depth).any(|gap| rect.bottom() + gap < self.height && border_line(horizontal(rect.bottom() + gap), wide_scan));
        let left = (1..=depth).any(|gap| rect.x.checked_sub(gap).is_some_and(|x| border_line(vertical(x), wide_scan)));
        let right = (0..depth).any(|gap| rect.right() + gap < self.width && border_line(vertical(rect.right() + gap), wide_scan));
        [top, bottom, left, right].into_iter().filter(|found| *found).count()
    }
}

pub(crate) fn median(histogram: &[usize]) -> f64 {
    let count: usize = histogram.iter().sum();
    if count == 0 {
        return f64::INFINITY;
    }
    let mut total = 0;
    let mut lower = None;
    for (value, occurrences) in histogram.iter().enumerate() {
        total += occurrences;
        if total > (count - 1) / 2 && lower.is_none() {
            lower = Some(value);
        }
        if total > count / 2 {
            return (lower.unwrap_or(value) + value) as f64 * 0.5;
        }
    }
    f64::INFINITY
}

fn border_line(values: impl Iterator<Item = u8>, wide_scan: bool) -> bool {
    let mut histogram = [0; 256];
    let mut total = 0;
    for value in values {
        histogram[value as usize] += 1;
        total += 1;
    }
    if total < if wide_scan { 8 } else { 1 } {
        return false;
    }
    let (low, high, tolerance) = if wide_scan { (40.0, 125.0, 22.0) } else { (55.0, 110.0, 18.0) };
    let middle = median(&histogram);
    if !(low..=high).contains(&middle) {
        return false;
    }
    let matching: usize = histogram[(middle - tolerance).ceil() as usize..=(middle + tolerance).floor() as usize].iter().sum();
    matching * 10 >= total * 7
}
