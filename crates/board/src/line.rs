use std::hash::{BuildHasher, RandomState};

use serde_json::{Map, Value, json};

use crate::edit::number;
use crate::{normalized, read_color, set, write_color};

const KEYS: [&str; 11] = [
    "id",
    "from",
    "to",
    "arrow",
    "bend",
    "weight",
    "dashed",
    "label",
    "labelHidden",
    "color",
    "locked",
];

pub(crate) fn new_id() -> String {
    format!("{:08x}", RandomState::new().hash_one(0) as u32)
}

#[derive(Clone, Debug, PartialEq)]
pub enum End {
    Card(String),
    Pin { card: String, x: f64, y: f64 },
    Column(String),
    ColumnPin { column: String, x: f64, y: f64 },
    Loose { x: f64, y: f64 },
}

impl End {
    pub fn card(&self) -> Option<&str> {
        match self {
            End::Card(card) | End::Pin { card, .. } => Some(card),
            _ => None,
        }
    }

    pub fn column(&self) -> Option<&str> {
        match self {
            End::Column(column) | End::ColumnPin { column, .. } => Some(column),
            _ => None,
        }
    }

    pub fn is_loose(&self) -> bool {
        matches!(self, End::Loose { .. })
    }

    fn is_pin(&self) -> bool {
        matches!(self, End::Pin { .. } | End::ColumnPin { .. })
    }

    pub fn can_join(&self, other: &End) -> bool {
        let is_same = (self.card(), self.column()) == (other.card(), other.column());
        self.is_pin() && other.is_pin() || self.is_loose() || !is_same
    }

    pub fn rename(&mut self, from: &str, to: &str) {
        if let End::Card(card) | End::Pin { card, .. } = self
            && card == from
        {
            *card = to.into();
        }
    }

    fn read(value: &Value) -> Option<Self> {
        if let Some(card) = value.as_str() {
            return Some(End::Card(card.into()));
        }
        let end = value.as_object()?;
        let number = |key| end.get(key).and_then(Value::as_f64);
        let spot = number("x").zip(number("y"));
        if let Some(column) = end.get("column") {
            let column = column.as_str()?.into();
            return Some(match spot {
                Some((x, y)) => End::ColumnPin {
                    column,
                    x: x.clamp(0.0, 1.0),
                    y: y.clamp(0.0, 1.0),
                },
                None => End::Column(column),
            });
        }
        let card = end.get("card").map(|card| card.as_str().map(String::from));
        let (x, y) = spot?;
        Some(match card {
            Some(card) => End::Pin {
                card: card?,
                x: x.clamp(0.0, 1.0),
                y: y.clamp(0.0, 1.0),
            },
            None => End::Loose { x, y },
        })
    }

    fn value(&self) -> Value {
        match self {
            End::Card(card) => normalized(card).into(),
            End::Pin { card, x, y } => {
                let (x, y) = (number(share(*x)), number(share(*y)));
                json!({ "card": normalized(card), "x": x, "y": y })
            }
            End::Column(column) => json!({ "column": column }),
            End::ColumnPin { column, x, y } => {
                let (x, y) = (number(share(*x)), number(share(*y)));
                json!({ "column": column, "x": x, "y": y })
            }
            End::Loose { x, y } => json!({ "x": number(x.round()), "y": number(y.round()) }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arrow {
    None,
    Start,
    End,
    Both,
}

impl Arrow {
    const ALL: [Arrow; 4] = [Arrow::None, Arrow::Start, Arrow::End, Arrow::Both];

    pub fn new(start: bool, end: bool) -> Self {
        match (start, end) {
            (false, false) => Arrow::None,
            (true, false) => Arrow::Start,
            (false, true) => Arrow::End,
            (true, true) => Arrow::Both,
        }
    }

    pub fn has_start(self) -> bool {
        matches!(self, Arrow::Start | Arrow::Both)
    }

    pub fn has_end(self) -> bool {
        matches!(self, Arrow::End | Arrow::Both)
    }

    fn name(self) -> &'static str {
        match self {
            Arrow::None => "none",
            Arrow::Start => "start",
            Arrow::End => "end",
            Arrow::Both => "both",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Weight {
    Thin,
    #[default]
    Medium,
    Thick,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub along: f64,
    pub off: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    pub from: End,
    pub to: End,
    pub arrow: Arrow,
    pub bend: Option<Bend>,
    pub weight: Weight,
    pub is_dashed: bool,
    pub label: Option<String>,
    pub hides_label: bool,
    pub color: Option<u32>,
    pub is_locked: bool,
    unknown: Map<String, Value>,
}

impl Line {
    pub fn new(from: End, to: End) -> Self {
        Self {
            id: new_id(),
            from,
            to,
            arrow: Arrow::End,
            bend: None,
            weight: Weight::Medium,
            is_dashed: false,
            label: None,
            hides_label: false,
            color: None,
            is_locked: false,
            unknown: Map::new(),
        }
    }

    pub fn rounded(mut self) -> Self {
        for end in self.ends_mut() {
            match end {
                End::Card(_) | End::Column(_) => {}
                End::Pin { x, y, .. } | End::ColumnPin { x, y, .. } => {
                    (*x, *y) = (share(*x), share(*y))
                }
                End::Loose { x, y } => (*x, *y) = (x.round(), y.round()),
            }
        }
        if let Some(Bend { along, off }) = &mut self.bend {
            (*along, *off) = (rounded(*along, 4), rounded(*off, 1));
        }
        self
    }

    pub fn ends(&self) -> [&End; 2] {
        [&self.from, &self.to]
    }

    pub fn ends_mut(&mut self) -> [&mut End; 2] {
        [&mut self.from, &mut self.to]
    }

    pub fn touches(&self, card: &str) -> bool {
        self.ends().iter().any(|end| end.card() == Some(card))
    }

    pub(crate) fn read(value: &Value) -> Option<Self> {
        let entry = value.as_object()?;
        let text = |key| entry.get(key).and_then(Value::as_str);
        let is_on = |key| entry.get(key) == Some(&Value::Bool(true));
        let arrow = text("arrow");
        let mut arrows = Arrow::ALL.into_iter();
        let bend = entry.get("bend").and_then(|bend| {
            let number = |key| bend.get(key)?.as_f64();
            Some(Bend {
                along: number("along")?,
                off: number("off")?,
            })
        });
        let label = text("label").map(str::trim).filter(|it| !it.is_empty());
        let unknown = entry.iter().filter(|(key, _)| !KEYS.contains(&&***key));
        let line = Self {
            id: text("id").filter(|id| !id.is_empty())?.into(),
            from: End::read(entry.get("from")?)?,
            to: End::read(entry.get("to")?)?,
            arrow: arrows
                .find(|it| Some(it.name()) == arrow)
                .unwrap_or(Arrow::End),
            bend,
            weight: match text("weight") {
                Some("thin") => Weight::Thin,
                Some("thick") => Weight::Thick,
                _ => Weight::Medium,
            },
            is_dashed: is_on("dashed"),
            hides_label: label.is_some() && is_on("labelHidden"),
            label: label.map(String::from),
            color: read_color(value),
            is_locked: is_on("locked"),
            unknown: unknown.map(|(k, v)| (k.clone(), v.clone())).collect(),
        };
        line.from.can_join(&line.to).then_some(line)
    }

    pub(crate) fn values(&self) -> [Option<Value>; KEYS.len()] {
        let bend = self.bend.map(
            |Bend { along, off }| json!({ "along": number(rounded(along, 4)), "off": number(rounded(off, 1)) }),
        );
        let weight = match self.weight {
            Weight::Thin => Some("thin"),
            Weight::Medium => None,
            Weight::Thick => Some("thick"),
        };
        let on = |is_on: bool| is_on.then_some(Value::Bool(true));
        [
            Some(self.id.clone().into()),
            Some(self.from.value()),
            Some(self.to.value()),
            Some(self.arrow.name().into()),
            bend,
            weight.map(Value::from),
            on(self.is_dashed),
            self.label.clone().map(Value::from),
            on(self.label.is_some() && self.hides_label),
            self.color.map(|color| write_color(color).into()),
            on(self.is_locked),
        ]
    }

    pub(crate) fn entry(&self) -> Map<String, Value> {
        let mut entry = Map::new();
        for (key, value) in KEYS.into_iter().zip(self.values()) {
            set(&mut entry, key, value);
        }
        entry.extend(self.unknown.clone());
        entry
    }

    pub(crate) fn change(&self, to: &Line, entry: &mut Map<String, Value>) -> bool {
        let Some(shown) = Line::read(&Value::Object(entry.clone())) else {
            return false;
        };
        let changes = KEYS.into_iter().zip(self.values()).zip(to.values());
        let changes: Vec<_> = changes
            .zip(shown.values())
            .filter(|(((_, from), to), _)| from != to)
            .collect();
        if changes.iter().any(|(((_, from), _), shown)| from != shown) {
            return false;
        }
        for (((key, _), to), _) in changes {
            set(entry, key, to);
        }
        true
    }
}

fn rounded(value: f64, digits: i32) -> f64 {
    let scale = 10_f64.powi(digits);
    (value * scale).round() / scale
}

fn share(value: f64) -> f64 {
    rounded(value.clamp(0.0, 1.0), 4)
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineChange {
    pub from: Option<Line>,
    pub to: Option<Line>,
}

impl LineChange {
    pub fn back(self) -> Self {
        Self {
            from: self.to,
            to: self.from,
        }
    }

    pub fn rename(&mut self, from: &str, to: &str) {
        let lines = [&mut self.from, &mut self.to].into_iter().flatten();
        let ends = lines.flat_map(Line::ends_mut);
        ends.for_each(|end| end.rename(from, to));
    }

    pub fn id(&self) -> &str {
        let line = self.from.as_ref().or(self.to.as_ref());
        line.map_or("", |line| &line.id)
    }
}
