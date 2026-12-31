#[derive(Clone, Debug, PartialEq)]
pub struct Hop {
    from: Vec<String>,
    to: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
    pub path: Vec<String>,
    pub way: Vec<Hop>,
}

impl Level {
    pub fn home() -> Self {
        Self::default()
    }

    pub fn trail(&self) -> Vec<Level> {
        let boards = self.way.iter().map(|hop| &hop.from).chain([&self.path]);
        let boards = boards.enumerate().flat_map(|(at, board)| {
            let entered = at.checked_sub(1).map_or(1, |last| self.way[last].to.len());
            (entered..=board.len()).map(move |end| Level {
                path: board[..end].to_vec(),
                way: self.way[..at].to_vec(),
            })
        });
        boards.collect()
    }

    pub fn above(&self) -> Option<Level> {
        let mut trail = self.trail();
        trail.pop()?;
        Some(trail.pop().unwrap_or_default())
    }

    pub fn enter(&self, to: Vec<String>, by_shortcut: bool) -> Level {
        let known = self.trail().into_iter().find(|level| level.path == to);
        known.unwrap_or_else(|| {
            let hop = by_shortcut.then(|| Hop {
                from: self.path.clone(),
                to: to.clone(),
            });
            Level {
                path: to,
                way: self.way.iter().cloned().chain(hop).collect(),
            }
        })
    }

    pub fn paths_mut(&mut self) -> impl Iterator<Item = &mut Vec<String>> {
        let hops = self.way.iter_mut();
        hops.flat_map(|hop| [&mut hop.from, &mut hop.to])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> Vec<String> {
        text.split_terminator('/').map(String::from).collect()
    }

    fn trail(level: &Level) -> String {
        let trail = level.trail().into_iter();
        let names = trail.map(|level| level.path.join("/"));
        names.collect::<Vec<_>>().join(" > ")
    }

    #[test]
    fn the_trail_shows_the_way_in() {
        let crew = Level::home().enter(path("Crew"), false);
        let hot = crew.enter(path("Menu/Hot"), true);
        assert_eq!(trail(&hot), "Crew > Menu/Hot");
        let tea = hot.enter(path("Menu/Hot/Tea"), false);
        assert_eq!(trail(&tea), "Crew > Menu/Hot > Menu/Hot/Tea");
        assert_eq!(tea.above(), Some(hot.clone()));
        assert_eq!(hot.above(), Some(crew));
        assert_eq!(trail(&Level::home().enter(path("A/B"), true)), "A/B");
    }

    #[test]
    fn going_back_to_a_board_of_the_trail_cuts_it() {
        let crew = Level::home().enter(path("Crew"), false);
        let menu = crew.enter(path("Menu"), true);
        assert_eq!(menu.enter(path("Crew"), true), crew);
        let above = menu.enter(path("Cast"), true).enter(path("Menu"), true);
        assert_eq!(above, menu);
    }

    #[test]
    fn home_is_above_the_first_board() {
        let menu = Level::home().enter(path("Menu"), false);
        assert_eq!(menu.above(), Some(Level::home()));
        assert_eq!(Level::home().above(), None);
    }
}
