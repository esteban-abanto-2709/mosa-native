use std::collections::HashMap;

use board::{Layers, Restack};
use gpui_kit::*;

use super::Canvas;
use super::columns::Layer;
use super::history::Changes;

impl Canvas {
    pub(super) fn can_restack(&self) -> bool {
        !self.has_only_lines() && self.selected_cards().all(|card| card.slot.is_none())
    }

    pub fn restack(&mut self, to_front: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_down(window, cx);
        if !self.can_restack() {
            return;
        }
        let is_chosen = |layer: &Layer| match layer {
            Layer::Card(index) => self.selected.contains(&self.cards[*index].name),
            Layer::Column(index) => self.selected_columns.contains(&self.columns[*index].id),
        };
        let before = self.loose_layers();
        let (chosen, rest): (Vec<_>, Vec<_>) = before.iter().copied().partition(is_chosen);
        let after = if to_front {
            [rest, chosen].concat()
        } else {
            [chosen, rest].concat()
        };
        if after == before {
            return;
        }
        let mut to = Layers::default();
        let mut above = HashMap::new();
        for layer in after {
            match layer {
                Layer::Card(index) => to.cards.push(self.cards[index].name.clone()),
                Layer::Column(index) => {
                    let id = &self.columns[index].id;
                    above.insert(id.clone(), to.cards.last().cloned());
                    to.columns.push(id.clone());
                }
            }
        }
        let ids = above.keys().cloned().collect();
        let changes = Changes {
            columns: self.changed_columns(&ids, |column| column.above = above[&column.id].clone()),
            order: Some(Restack {
                from: self.order_of(&to),
                to,
            }),
            ..Changes::default()
        };
        self.put_back(changes, None, window, cx);
    }

    fn order_of(&self, layers: &Layers) -> Layers {
        let cards = self.cards.iter().map(|card| &card.name);
        let columns = self.columns.iter().map(|column| &column.id);
        Layers {
            cards: cards
                .filter(|it| layers.cards.contains(it))
                .cloned()
                .collect(),
            columns: columns
                .filter(|it| layers.columns.contains(it))
                .cloned()
                .collect(),
        }
    }

    pub(super) fn show_order(&mut self, order: &Layers) {
        let names: Vec<_> = self.cards.iter().map(|card| card.name.clone()).collect();
        reorder(&mut self.cards, |card| &card.name, &order.cards);
        reorder(&mut self.columns, |column| &column.id, &order.columns);
        self.follow_cards(&names);
    }

    pub(super) fn refuse_order(&mut self, order: &Restack) {
        if self.order_of(&order.to) == order.to {
            self.show_order(&order.from);
        }
    }
}

fn reorder<T>(items: &mut Vec<T>, id: impl Fn(&T) -> &String, order: &[String]) {
    let rank = |item: &T| order.iter().position(|it| it == id(item));
    let places = items.iter().enumerate();
    let places = places.filter(|(_, item)| rank(item).is_some());
    let places: Vec<_> = places.map(|(at, _)| at).collect();
    let mut moved: Vec<_> = items.extract_if(.., |item| rank(item).is_some()).collect();
    moved.sort_by_key(|item| rank(item));
    for (at, item) in places.into_iter().zip(moved) {
        items.insert(at, item);
    }
}
