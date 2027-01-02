use std::sync::Arc;

use gpui_kit::*;
use image::{Frame, RgbaImage};

use super::geometry::{Spot, View};
use crate::theme::palette;

const GAP: f64 = 10.0;
const RADIUS: f64 = 0.7;
const FIRST_DOT: f64 = 5.7;
const TILE_SIDE: f64 = 256.0;
const SAMPLES: u32 = 8;

pub fn snap(length: f64) -> f64 {
    (length / GAP + 0.5).floor() * GAP
}

pub fn snap_spot(spot: Spot) -> Spot {
    Spot {
        x: snap(spot.x),
        y: snap(spot.y),
    }
}

#[derive(Default)]
pub struct Grid {
    tile: Option<Tile>,
}

struct Tile {
    pattern: Pattern,
    color: Hsla,
    image: Arc<RenderImage>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pattern {
    scale: f64,
    cells: u32,
}

impl Pattern {
    fn new(scale: f64) -> Self {
        let cells = (TILE_SIDE / (GAP * scale)).ceil() as u32;
        Self { scale, cells }
    }

    fn step(self) -> f64 {
        f64::from(self.cells) * GAP * self.scale
    }

    fn side(self) -> u32 {
        self.step().round() as u32
    }

    fn places(self, corner: f64, length: f64) -> impl Iterator<Item = f64> + Clone {
        let first = -(corner * self.scale).rem_euclid(self.step());
        let count = ((length - first) / self.step()).ceil() as u32;
        (0..count).map(move |index| (first + f64::from(index) * self.step()).round())
    }

    fn draw(self, color: Hsla) -> RgbaImage {
        let color = color.to_rgb();
        let [blue, green, red] =
            [color.b, color.g, color.r].map(|part| (part * 255.0).round() as u8);
        let side = self.side();
        let radius = RADIUS * self.scale;
        let period = f64::from(side) / f64::from(self.cells);
        let centers = (0..self.cells).map(|cell| f64::from(cell) * period + FIRST_DOT * self.scale);
        let reach = |at: f64| (at - radius).floor() as u32..((at + radius).ceil() as u32).min(side);
        let mut tile = RgbaImage::new(side, side);
        for (middle_x, middle_y) in centers
            .clone()
            .flat_map(|x| centers.clone().map(move |y| (x, y)))
        {
            for (x, y) in reach(middle_x).flat_map(|x| reach(middle_y).map(move |y| (x, y))) {
                let share = covered(f64::from(x) - middle_x, f64::from(y) - middle_y, radius);
                let pixel = tile.get_pixel_mut(x, y);
                let alpha = pixel.0[3].saturating_add((share * 255.0).round() as u8);
                pixel.0 = [blue, green, red, alpha];
            }
        }
        tile
    }
}

fn covered(left: f64, top: f64, radius: f64) -> f64 {
    let spots = (0..SAMPLES).map(|index| (f64::from(index) + 0.5) / f64::from(SAMPLES));
    let all = spots
        .clone()
        .flat_map(|x| spots.clone().map(move |y| (left + x, top + y)));
    let inside = all.filter(|(x, y)| x.hypot(*y) <= radius).count();
    inside as f64 / f64::from(SAMPLES * SAMPLES)
}

impl Grid {
    pub fn paint(&mut self, bounds: Bounds<Pixels>, view: View, window: &mut Window, cx: &App) {
        let density = f64::from(window.scale_factor());
        let pattern = Pattern::new(view.zoom * density);
        let image = self.tile(pattern, palette(cx).canvas_dot, window);
        let logical = |length: f64| px((length / density) as f32);
        let side = logical(f64::from(pattern.side()));
        let rows = pattern.places(view.corner.y, f64::from(bounds.size.height) * density);
        let columns = pattern.places(view.corner.x, f64::from(bounds.size.width) * density);
        for (x, y) in rows.flat_map(|y| columns.clone().map(move |x| (x, y))) {
            let origin = bounds.origin + point(logical(x), logical(y));
            let area = Bounds::new(origin, size(side, side));
            let _ = window.paint_image(area, area, Corners::default(), image.clone(), 0, false);
        }
    }

    fn tile(&mut self, pattern: Pattern, color: Hsla, window: &mut Window) -> Arc<RenderImage> {
        if let Some(tile) = &self.tile
            && tile.pattern == pattern
            && tile.color == color
        {
            return tile.image.clone();
        }
        let image = Arc::new(RenderImage::new(vec![Frame::new(pattern.draw(color))]));
        let old = self.tile.replace(Tile {
            pattern,
            color,
            image: image.clone(),
        });
        if let Some(old) = old {
            let _ = window.drop_image(old.image);
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn the_dots_follow_the_board_at_every_zoom() {
        for scale in [0.25, 0.6, 1.0, 1.0867, 1.5, 2.0, 3.0] {
            let pattern = Pattern::new(scale);
            let tile = pattern.draw(white());
            for corner in [-1234.5, -3.0, 0.0, 7.25, 98765.4] {
                let places: Vec<_> = pattern.places(corner, 1000.0).collect();
                assert!(places[0] <= 0.0);
                assert!(places[places.len() - 1] + pattern.step() >= 999.0);
                for place in places {
                    let on_board = corner + place / scale;
                    let off = (on_board / GAP - (on_board / GAP).round()) * GAP * scale;
                    assert!(off.abs() <= 0.51, "{scale} {corner}: {off}");
                }
            }
            let middle = (FIRST_DOT * scale) as u32;
            let empty = (0.5 * scale) as u32;
            assert!(tile.get_pixel(middle, middle).0[3] > 0, "{scale}");
            if scale >= 1.0 {
                assert_eq!(tile.get_pixel(empty, empty).0[3], 0, "{scale}");
            }
        }
    }
}
