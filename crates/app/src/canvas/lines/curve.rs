use board::{Arrow, Bend};

use crate::canvas::geometry::{Area, Spot};

const HALVINGS: usize = 20;
const PIECES: usize = 48;
const BADGE_GAP: f64 = 1.0;
const BADGE_REACH: f64 = 40.0;
const BADGE_STEP: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub center: Spot,
    pub wall: Option<Area>,
    pub badges: [Option<Badge>; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Badge {
    pub area: Area,
    pub tip: Tip,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tip {
    pub length: f64,
    pub width: f64,
}

impl Badge {
    fn is_near(&self, spot: Spot) -> bool {
        let Area { x, y, w, h } = self.area;
        let radius = h / 2.0;
        let middle = Spot {
            x: spot.x.clamp(x + radius, (x + w - radius).max(x + radius)),
            y: y + radius,
        };
        spot.distance(middle) - radius < BADGE_GAP
    }

    fn is_under(&self, tip: Spot, along: Spot) -> bool {
        let Tip { length, width } = self.tip;
        let edge = |share: f64, side: f64| Spot {
            x: tip.x + along.x * length * share - along.y * width * side / 2.0,
            y: tip.y + along.y * length * share + along.x * width * side / 2.0,
        };
        let outline = [
            tip,
            edge(0.5, 0.5),
            edge(0.5, -0.5),
            edge(1.0, 1.0),
            edge(1.0, -1.0),
        ];
        outline.into_iter().any(|spot| self.is_near(spot))
    }
}

impl Shape {
    pub fn point(center: Spot) -> Self {
        Self {
            center,
            wall: None,
            badges: [None; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub start: Spot,
    pub control: Spot,
    pub end: Spot,
}

impl Curve {
    pub fn new(start: Spot, end: Spot, bend: Option<Bend>) -> Self {
        let middle = bend.map_or(start.toward(end, 0.5), |bend| bent(start, end, bend));
        Self {
            start,
            control: Spot {
                x: 2.0 * middle.x - (start.x + end.x) / 2.0,
                y: 2.0 * middle.y - (start.y + end.y) / 2.0,
            },
            end,
        }
    }

    pub fn at(&self, share: f64) -> Spot {
        self.blossom(share, share)
    }

    pub fn part(&self, from: f64, to: f64) -> Self {
        Self {
            start: self.at(from),
            control: self.blossom(from, to),
            end: self.at(to),
        }
    }

    pub fn points(&self) -> impl Iterator<Item = Spot> + use<> {
        let curve = *self;
        (0..=PIECES).map(move |index| curve.at(index as f64 / PIECES as f64))
    }

    pub fn distance(&self, spot: Spot) -> f64 {
        let ends = self.points().zip(self.points().skip(1));
        ends.map(|(a, b)| {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length = dx * dx + dy * dy;
            let along = ((spot.x - a.x) * dx + (spot.y - a.y) * dy) / length;
            let share = if length > 0.0 {
                along.clamp(0.0, 1.0)
            } else {
                0.0
            };
            a.toward(b, share).distance(spot)
        })
        .fold(f64::INFINITY, f64::min)
    }

    pub fn touches(&self, area: &Area) -> bool {
        let ends = self.points().zip(self.points().skip(1));
        ends.into_iter().any(|(a, b)| crosses(a, b, area))
    }

    pub fn area(&self) -> Area {
        let mut points = self.points();
        let first = points.next().unwrap_or(self.start);
        let (least, most) = points.fold((first, first), |(least, most), spot| {
            let least = Spot {
                x: least.x.min(spot.x),
                y: least.y.min(spot.y),
            };
            let most = Spot {
                x: most.x.max(spot.x),
                y: most.y.max(spot.y),
            };
            (least, most)
        });
        Area::between(least, most)
    }

    fn blossom(&self, a: f64, b: f64) -> Spot {
        let first = self.start.toward(self.control, a);
        first.toward(self.control.toward(self.end, a), b)
    }

    fn reversed(&self) -> Self {
        Self {
            start: self.end,
            control: self.control,
            end: self.start,
        }
    }

    fn exit(&self, shape: &Shape) -> f64 {
        let Some(Area { x, y, w, h }) = shape.wall else {
            return 0.0;
        };
        let Curve {
            start,
            control,
            end,
        } = self;
        let across = [x, x + w].map(|wall| reach(start.x, control.x, end.x, wall));
        let down = [y, y + h].map(|wall| reach(start.y, control.y, end.y, wall));
        let walls = across.into_iter().chain(down).flatten().flatten();
        walls.filter(|share| *share >= 0.0).fold(1.0, f64::min)
    }

    fn clear(&self, shape: &Shape) -> f64 {
        let start = self.exit(shape);
        let badges = || shape.badges.iter().flatten();
        let Some(wall) = shape.wall.filter(|_| badges().next().is_some()) else {
            return start;
        };
        let (mut clear, mut share) = (start, start);
        while share < 1.0 {
            let tip = self.at(share);
            let across = (wall.x - tip.x).max(tip.x - wall.x - wall.w).max(0.0);
            let down = (wall.y - tip.y).max(tip.y - wall.y - wall.h).max(0.0);
            let from = self.start.toward(self.control, share);
            let to = self.control.toward(self.end, share);
            let speed = from.distance(to);
            if across.hypot(down) > BADGE_REACH || speed == 0.0 {
                break;
            }
            let along = Spot {
                x: (to.x - from.x) / speed,
                y: (to.y - from.y) / speed,
            };
            share += BADGE_STEP / (2.0 * speed);
            if badges().any(|badge| badge.is_under(tip, along)) {
                clear = share;
            }
        }
        clear.min(1.0)
    }

    fn back(&self, size: f64) -> f64 {
        let (mut near, mut far) = (0.0, 1.0);
        for _ in 0..HALVINGS {
            let share = (near + far) / 2.0;
            if self.at(share).distance(self.start) < size {
                near = share;
            } else {
                far = share;
            }
        }
        far
    }

    fn head(&self, size: f64) -> (f64, Option<[Spot; 3]>) {
        let share = self.back(size);
        (share, head_at(self.start, self.at(share), size))
    }
}

fn bent(a: Spot, b: Spot, bend: Bend) -> Spot {
    let base = a.toward(b, bend.along);
    let length = a.distance(b);
    if length == 0.0 {
        return Spot {
            x: base.x,
            y: base.y + bend.off,
        };
    }
    Spot {
        x: base.x - (b.y - a.y) / length * bend.off,
        y: base.y + (b.x - a.x) / length * bend.off,
    }
}

pub fn bend_through(a: Spot, b: Spot, middle: Spot) -> Bend {
    let (dx, dy, length) = (b.x - a.x, b.y - a.y, a.distance(b));
    let (x, y) = (middle.x - a.x, middle.y - a.y);
    if length == 0.0 {
        return Bend { along: 0.5, off: y };
    }
    Bend {
        along: (x * dx + y * dy) / (length * length),
        off: (y * dx - x * dy) / length,
    }
}

fn reach(a: f64, control: f64, b: f64, wall: f64) -> [Option<f64>; 2] {
    let (square, half, rest) = (a - 2.0 * control + b, control - a, a - wall);
    if square.abs() < 1e-9 {
        return [(half != 0.0).then_some(-rest / (2.0 * half)), None];
    }
    let root = (half * half - square * rest).sqrt();
    [(-half - root) / square, (-half + root) / square]
        .map(|share| share.is_finite().then_some(share))
}

fn crosses(a: Spot, b: Spot, area: &Area) -> bool {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    let sides = [
        (a.x, b.x - a.x, area.x, area.x + area.w),
        (a.y, b.y - a.y, area.y, area.y + area.h),
    ];
    for (from, by, least, most) in sides {
        if by == 0.0 {
            if from < least || from > most {
                return false;
            }
            continue;
        }
        let (one, other) = ((least - from) / by, (most - from) / by);
        enter = enter.max(one.min(other));
        leave = leave.min(one.max(other));
    }
    enter <= leave
}

fn head_at(tip: Spot, toward: Spot, size: f64) -> Option<[Spot; 3]> {
    let length = tip.distance(toward);
    if length == 0.0 {
        return None;
    }
    let (x, y) = ((tip.x - toward.x) / length, (tip.y - toward.y) / length);
    let wing = |side: f64| Spot {
        x: tip.x - x * size - y * size * side / 2.0,
        y: tip.y - y * size + x * size * side / 2.0,
    };
    Some([tip, wing(1.0), wing(-1.0)])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path {
    pub full: Curve,
    pub range: (f64, f64),
    pub shown: Curve,
    pub middle: Spot,
}

impl Path {
    pub fn new(from: &Shape, to: &Shape, bend: Option<Bend>) -> Self {
        let full = Curve::new(from.center, to.center, bend);
        let back = full.reversed();
        let clear = (full.clear(from), 1.0 - back.clear(to));
        let cut = (full.exit(from), 1.0 - back.exit(to));
        let mut ranges = [clear, cut].into_iter();
        let range = ranges.find(|(start, end)| start < end);
        let range = range.unwrap_or((0.0, 1.0));
        let middle = if bend.is_some() {
            0.5
        } else {
            (range.0 + range.1) / 2.0
        };
        Self {
            full,
            range,
            shown: full.part(range.0, range.1),
            middle: full.at(middle),
        }
    }

    pub fn hidden(&self) -> [Curve; 2] {
        let (start, end) = self.range;
        [self.full.part(0.0, start), self.full.part(end, 1.0)]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub body: Option<Curve>,
    pub heads: Vec<[Spot; 3]>,
}

impl Stroke {
    pub fn new(curve: &Curve, arrow: Arrow, size: f64) -> Self {
        let start = arrow.has_start().then(|| curve.head(size));
        let end = arrow.has_end().then(|| curve.reversed().head(size));
        let share = |head: &Option<(f64, _)>| head.as_ref().map_or(0.0, |(share, _)| *share);
        let (from, to) = (share(&start), 1.0 - share(&end));
        Self {
            body: (from < to).then(|| curve.part(from, to)),
            heads: [start, end]
                .into_iter()
                .flatten()
                .filter_map(|(_, head)| head)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(x: f64, y: f64) -> Spot {
        Spot { x, y }
    }

    fn near(a: Spot, b: Spot) {
        assert!(a.distance(b) < 0.01, "{a:?} {b:?}");
    }

    fn boxed(x: f64, y: f64, gap: f64) -> Shape {
        Shape {
            center: spot(x, y),
            wall: Some(Area {
                x: x - 50.0 - gap,
                y: y - 20.0 - gap,
                w: 100.0 + 2.0 * gap,
                h: 40.0 + 2.0 * gap,
            }),
            badges: [None; 3],
        }
    }

    #[test]
    fn a_curve_goes_through_its_middle_and_keeps_its_bend_when_an_end_moves() {
        let (a, b, middle) = (spot(10.0, 20.0), spot(310.0, 60.0), spot(90.0, 250.0));
        let bend = bend_through(a, b, middle);
        near(Curve::new(a, b, Some(bend)).at(0.5), middle);
        let b = spot(-200.0, 400.0);
        let moved = bend_through(a, b, Curve::new(a, b, Some(bend)).at(0.5));
        assert!((moved.along - bend.along).abs() < 1e-9);
        assert!((moved.off - bend.off).abs() < 1e-9);
    }

    #[test]
    fn a_straight_line_is_cut_at_the_edge_of_both_cards() {
        let path = Path::new(&boxed(0.0, 0.0, 0.0), &boxed(400.0, 0.0, 13.0), None);
        near(path.shown.start, spot(50.0, 0.0));
        near(path.shown.end, spot(337.0, 0.0));
        near(path.middle, spot(193.5, 0.0));
        let [before, after] = path.hidden();
        near(before.start, spot(0.0, 0.0));
        near(after.end, spot(400.0, 0.0));
    }

    #[test]
    fn a_line_stops_before_the_badge_of_its_card() {
        let mut card = boxed(0.0, 0.0, 0.0);
        let area = Area {
            x: -60.0,
            y: 6.0,
            w: 38.0,
            h: 24.0,
        };
        for tip in [
            Tip::default(),
            Tip {
                length: 10.0,
                width: 10.0,
            },
        ] {
            let badge = Badge { area, tip };
            let other = Badge {
                area: Area { y: -200.0, ..area },
                tip,
            };
            card.badges = [Some(other), Some(badge), None];
            let down = Shape::point(spot(-164.0, 72.0));
            let path = Path::new(&card, &down, None);
            assert!(!badge.is_near(path.shown.start));
            assert!(path.shown.start.distance(spot(-50.0, 22.0)) < 30.0);
            near(path.shown.end, down.center);
            let back = Path::new(&down, &card, None);
            near(back.shown.end, path.shown.start);

            let right = Shape::point(spot(400.0, 0.0));
            near(Path::new(&card, &right, None).shown.start, spot(50.0, 0.0));
            let close = Shape::point(spot(-55.0, 21.0));
            assert!(Path::new(&card, &close, None).shown.start.x.is_finite());
        }
    }

    #[test]
    fn a_bent_line_leaves_through_the_side_it_curves_to() {
        let pin = Shape::point(spot(400.0, 0.0));
        let bend = Bend {
            along: 0.5,
            off: -300.0,
        };
        let path = Path::new(&boxed(0.0, 0.0, 0.0), &pin, Some(bend));
        assert!((path.shown.start.y + 20.0).abs() < 0.01 && path.shown.start.x < 50.0);
        near(path.shown.end, pin.center);
        near(path.middle, spot(200.0, -300.0));
    }

    #[test]
    fn cards_on_top_of_each_other_still_give_a_line_that_can_be_drawn() {
        let bends = [
            None,
            Some(Bend {
                along: 0.5,
                off: 80.0,
            }),
        ];
        for other in [boxed(10.0, 0.0, 0.0), boxed(0.0, 0.0, 0.0)] {
            for bend in bends {
                let path = Path::new(&boxed(0.0, 0.0, 0.0), &other, bend);
                let stroke = Stroke::new(&path.shown, Arrow::Both, 10.0);
                let heads = stroke.heads.iter().flatten().copied();
                let mut spots = path.shown.points().chain(heads);
                assert!(spots.all(|spot| spot.x.is_finite() && spot.y.is_finite()));
                assert!(path.shown.distance(spot(3.0, 4.0)).is_finite());
            }
        }
    }

    #[test]
    fn arrows_sit_on_the_ends_and_the_stroke_stops_at_their_base() {
        let curve = Curve::new(spot(0.0, 0.0), spot(100.0, 0.0), None);
        let stroke = Stroke::new(&curve, Arrow::End, 10.0);
        near(stroke.body.unwrap().end, spot(90.0, 0.0));
        let head = [spot(100.0, 0.0), spot(90.0, 5.0), spot(90.0, -5.0)];
        for (corner, expected) in stroke.heads[0].into_iter().zip(head) {
            near(corner, expected);
        }
        assert_eq!(Stroke::new(&curve, Arrow::Both, 13.0).heads.len(), 2);
        assert!(Stroke::new(&curve, Arrow::None, 10.0).heads.is_empty());
        assert_eq!(Stroke::new(&curve, Arrow::Both, 60.0).body, None);
    }

    #[test]
    fn a_line_knows_how_far_a_point_is_and_what_a_box_touches() {
        let bend = Bend {
            along: 0.5,
            off: 100.0,
        };
        let curve = Curve::new(spot(0.0, 0.0), spot(200.0, 0.0), Some(bend));
        assert!(curve.distance(spot(100.0, 104.0)) < 4.1);
        assert!(curve.distance(spot(100.0, 0.0)) > 40.0);
        let area = |x, y| Area {
            x,
            y,
            w: 20.0,
            h: 20.0,
        };
        assert!(curve.touches(&area(90.0, 90.0)));
        assert!(!curve.touches(&area(90.0, 0.0)));
        assert!((curve.area().h - 100.0).abs() < 0.1);
    }
}
