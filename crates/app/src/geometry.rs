const MARGIN: f64 = 40.0;
pub const FRAME: f64 = 160.0;
pub const FIT: f64 = 48.0;
pub const MIN_ZOOM: f64 = 0.25;
pub const MAX_ZOOM: f64 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
}

impl Spot {
    pub fn distance(self, other: Spot) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    pub fn toward(self, other: Spot, share: f64) -> Spot {
        Spot {
            x: self.x + (other.x - self.x) * share,
            y: self.y + (other.y - self.y) * share,
        }
    }

    pub fn moved(self, dx: f64, dy: f64) -> Self {
        if (dx, dy) == (0.0, 0.0) {
            return self;
        }
        Self {
            x: (self.x + dx).round(),
            y: (self.y + dy).round(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    pub fn between(a: Spot, b: Spot) -> Self {
        Self {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: (a.x - b.x).abs(),
            h: (a.y - b.y).abs(),
        }
    }

    pub fn contains(&self, spot: Spot) -> bool {
        let across = (self.x..=self.x + self.w).contains(&spot.x);
        across && (self.y..=self.y + self.h).contains(&spot.y)
    }

    pub fn overlaps(&self, other: &Area) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    pub fn joined(self, other: Area) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self {
            x,
            y,
            w: (self.x + self.w).max(other.x + other.w) - x,
            h: (self.y + self.h).max(other.y + other.h) - y,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub corner: Spot,
    pub zoom: f64,
}

impl View {
    pub fn around(spots: impl IntoIterator<Item = Spot>) -> Self {
        let corner = spots
            .into_iter()
            .reduce(|a, b| Spot {
                x: a.x.min(b.x),
                y: a.y.min(b.y),
            })
            .unwrap_or_default();
        Self {
            corner: Spot {
                x: corner.x - MARGIN,
                y: corner.y - MARGIN,
            },
            zoom: 1.0,
        }
    }

    pub fn framing(area: &Area, margin: f64, width: f64, height: f64) -> Self {
        let room = |size: f64| (size - 2.0 * margin).max(margin);
        let fits = (room(width) / area.w).min(room(height) / area.h);
        let zoom = fits.clamp(MIN_ZOOM, 1.0);
        Self {
            corner: Spot {
                x: area.x + (area.w - width / zoom) / 2.0,
                y: area.y + (area.h - height / zoom) / 2.0,
            },
            zoom,
        }
    }

    pub fn to_canvas(self, screen: Spot) -> Spot {
        Spot {
            x: self.corner.x + screen.x / self.zoom,
            y: self.corner.y + screen.y / self.zoom,
        }
    }

    pub fn to_screen(self, canvas: Spot) -> Spot {
        Spot {
            x: (canvas.x - self.corner.x) * self.zoom,
            y: (canvas.y - self.corner.y) * self.zoom,
        }
    }

    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.corner.x -= dx / self.zoom;
        self.corner.y -= dy / self.zoom;
    }

    pub fn zoom_at(&mut self, cursor: Spot, factor: f64) {
        let fixed = self.to_canvas(cursor);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.corner = Spot {
            x: fixed.x - cursor.x / self.zoom,
            y: fixed.y - cursor.y / self.zoom,
        };
    }
}

pub fn reading_order(areas: &[Area]) -> Vec<usize> {
    let mut left: Vec<_> = (0..areas.len()).collect();
    left.sort_by(|a, b| areas[*a].y.total_cmp(&areas[*b].y));
    let mut order = Vec::new();
    while let Some(first) = left.first() {
        let middle = areas[*first].y + areas[*first].h / 2.0;
        let in_row = left.partition_point(|index| areas[*index].y <= middle);
        let mut row: Vec<_> = left.drain(..in_row).collect();
        row.sort_by(|a, b| areas[*a].x.total_cmp(&areas[*b].x));
        order.extend(row);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let cursor = Spot { x: 310.0, y: 95.0 };
        let mut view = View::around([Spot { x: 80.0, y: 60.0 }, Spot { x: -30.0, y: 900.0 }]);
        view.pan(-55.0, 120.0);
        let before = view.to_canvas(cursor);

        for factor in [1.3, 1.3, 9.0, 0.7, 0.01] {
            view.zoom_at(cursor, factor);
            let after = view.to_canvas(cursor);
            assert!((before.x - after.x).abs() < 1e-9 && (before.y - after.y).abs() < 1e-9);
            assert!((MIN_ZOOM..=MAX_ZOOM).contains(&view.zoom));
        }
    }

    #[test]
    fn framing_shows_every_area_inside_the_margin() {
        let area = |x, y, w, h| Area { x, y, w, h };
        let all = [
            area(-900.0, 40.0, 300.0, 100.0),
            area(700.0, -500.0, 200.0, 80.0),
            area(0.0, 600.0, 10.0, 300.0),
        ];
        let whole = all.into_iter().reduce(Area::joined).unwrap();
        assert_eq!(whole, area(-900.0, -500.0, 1800.0, 1400.0));

        let view = View::framing(&whole, FIT, 1000.0, 700.0);
        for area in all {
            let start = view.to_screen(Spot {
                x: area.x,
                y: area.y,
            });
            let end = view.to_screen(Spot {
                x: area.x + area.w,
                y: area.y + area.h,
            });
            assert!(start.x >= FIT - 1e-9 && end.x <= 1000.0 - FIT + 1e-9);
            assert!(start.y >= FIT - 1e-9 && end.y <= 700.0 - FIT + 1e-9);
        }

        let small = View::framing(&all[2], FIT, 1000.0, 700.0);
        assert_eq!(small.zoom, 1.0);
        let huge = View::framing(&area(0.0, 0.0, 90000.0, 10.0), FIT, 1000.0, 700.0);
        assert_eq!(huge.zoom, MIN_ZOOM);
    }

    #[test]
    fn areas_are_read_by_rows() {
        let area = |x, y, h| Area { x, y, w: 100.0, h };
        let areas = [
            area(300.0, 210.0, 100.0),
            area(200.0, 0.0, 100.0),
            area(0.0, 30.0, 400.0),
            area(400.0, 49.0, 20.0),
            area(-50.0, 220.0, 0.0),
        ];
        assert_eq!(reading_order(&areas), [2, 1, 3, 4, 0]);
        assert!(reading_order(&[]).is_empty());
    }
}
