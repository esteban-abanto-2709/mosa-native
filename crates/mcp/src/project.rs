use std::fs;
use std::path::{Path, PathBuf};

use board::{Card, Contents, Error, Flaw};

pub struct Opened {
    pub root: PathBuf,
    pub path: Vec<String>,
    pub folder: PathBuf,
}

impl Opened {
    pub fn find(started: &Path, board: Option<&str>) -> Result<Self, String> {
        let (root, _) = board::find_project(started).ok_or_else(|| {
            format!(
                "{} is not a project of Mosa Native. Ask the user to open it in the app once.",
                started.display()
            )
        })?;
        let board = board.unwrap_or_default().trim_matches('/');
        let path: Vec<String> = board
            .split('/')
            .filter(|_| !board.is_empty())
            .map(String::from)
            .collect();
        let folder = path
            .iter()
            .fold(root.clone(), |folder, name| folder.join(name));
        let is_plain = |name: &String| {
            !name.is_empty() && !name.starts_with('.') && !name.contains(['\\', ':'])
        };
        if !path.iter().all(is_plain) || !folder.is_dir() || !is_inside(&root, &folder) {
            return Err(format!(
                "There is no board \"{board}\" in this project. Write the names of its folders, \
                 such as \"characters/villains\", or leave it out for Home."
            ));
        }
        Ok(Self { root, path, folder })
    }

    pub fn read(&self) -> Result<Contents, String> {
        board::open(&self.root, &self.path).map_err(explain)
    }
}

pub fn is_inside(root: &Path, file: &Path) -> bool {
    let real = fs::canonicalize(root).ok().zip(fs::canonicalize(file).ok());
    real.is_some_and(|(root, file)| file.starts_with(root))
}

pub fn find_card<'a>(contents: &'a Contents, name: &str) -> Result<&'a Card, String> {
    let mut cards = contents.cards.iter();
    cards.find(|card| card.name == name).ok_or_else(|| {
        format!(
            "There is no card \"{name}\" on this board. Write its exact name, with its extension, \
             as read_board gives it."
        )
    })
}

pub fn explain(error: Error) -> String {
    match error {
        Error::Io(error) => error.to_string(),
        Error::Damaged(flaw) => {
            let reason = match flaw {
                Flaw::Syntax(reason) => reason,
                Flaw::KeyNotList(key) => format!("\"{key}\" is not a list"),
                _ => "it is not an object".into(),
            };
            format!("The board.json of this board is damaged: {reason}. Fix it first.")
        }
        Error::Changed | Error::Moved(_) => {
            "It changed at the same time. Read the board again and repeat the change.".into()
        }
        Error::NotText => "The file is not plain text.".into(),
        Error::BadName => "That name can't be used for a file.".into(),
        Error::Taken => "That name is already taken.".into(),
        Error::Gone(name) => format!("\"{name}\" does not exist any more."),
        other => format!("{other:?}"),
    }
}
