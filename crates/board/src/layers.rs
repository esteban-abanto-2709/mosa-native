use std::path::Path;

use serde_json::Value;

use crate::{ColumnChange, Error, Layout, card_names, entry_name, normalized};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layers {
    pub cards: Vec<String>,
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Restack {
    pub from: Layers,
    pub to: Layers,
}

impl Restack {
    pub fn back(self) -> Self {
        Self {
            from: self.to,
            to: self.from,
        }
    }

    pub fn rename(&mut self, from: &str, to: &str) {
        let names = self.from.cards.iter_mut().chain(&mut self.to.cards);
        for name in names.filter(|name| *name == from) {
            *name = to.into();
        }
    }
}

pub fn restack(dir: &Path, order: &Restack, columns: &[ColumnChange]) -> Result<(), Error> {
    let mut layout = Layout::read(dir)?;
    if !columns.is_empty() {
        layout.change_columns(&card_names(dir)?, columns)?;
    }
    let Restack { from, to } = order;
    let cards = |layers: &Layers| layers.cards.iter().map(|name| normalized(name)).collect();
    layout.reorder("cards", entry_name, cards(from), cards(to))?;
    let id = |column: &Value| column.get("id")?.as_str().map(String::from);
    layout.reorder("columns", id, from.columns.clone(), to.columns.clone())?;
    layout.write(dir)
}

impl Layout {
    fn reorder(
        &mut self,
        key: &str,
        id: impl Fn(&Value) -> Option<String>,
        from: Vec<String>,
        to: Vec<String>,
    ) -> Result<(), Error> {
        if from == to {
            return Ok(());
        }
        let mut none = Vec::new();
        let entries = self.array(key).unwrap_or(&mut none);
        let place = |name: &String| {
            let mut entries = entries.iter();
            entries.position(|entry| id(entry).as_ref() == Some(name))
        };
        let places: Vec<_> = from.iter().filter_map(place).collect();
        if !places.is_sorted() {
            return Err(Error::Restacked);
        }
        let sorted: Vec<_> = to.iter().filter_map(place).collect();
        if sorted.len() != places.len() {
            return Err(Error::Restacked);
        }
        let sorted: Vec<_> = sorted.into_iter().map(|at| entries[at].clone()).collect();
        for (at, entry) in places.into_iter().zip(sorted) {
            entries[at] = entry;
        }
        Ok(())
    }
}
