use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf, absolute};
use std::sync::{Mutex, PoisonError};

use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::saver::board_name;

pub fn default_file() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("mosa-native/recent.json"))
}

pub fn read(file: &Path) -> io::Result<Vec<PathBuf>> {
    let bytes = match fs::read(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        bytes => bytes?,
    };
    let saved: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let folders = saved["folders"].as_array().map_or(&[][..], Vec::as_slice);
    Ok(folders
        .iter()
        .filter_map(Value::as_str)
        .map(PathBuf::from)
        .collect())
}

pub fn add(file: &Path, folder: &Path, board: Option<&Path>) -> io::Result<()> {
    let folder: PathBuf = absolute(folder)?.components().collect();
    let real = folder.canonicalize().ok();
    let is_same =
        |other: &Path| other == folder || (real.is_some() && other.canonicalize().ok() == real);
    change(file, |folders| {
        folders.retain(|other| !is_same(other) && Some(&**other) != board);
        folders.insert(0, folder.clone());
    })
}

pub fn remove(file: &Path, folder: &Path) -> io::Result<()> {
    change(file, |folders| folders.retain(|other| other != folder))
}

pub fn search<T>(folders: &[T], typed: &str, path: impl Fn(&T) -> &Path) -> Vec<usize> {
    let wanted = plain(typed.trim());
    let (mut by_name, mut by_path) = (Vec::new(), Vec::new());
    for (index, folder) in folders.iter().enumerate() {
        let path = path(folder);
        if plain(&board_name(path)).contains(&wanted) {
            by_name.push(index);
        } else if plain(&path.to_string_lossy()).contains(&wanted) {
            by_path.push(index);
        }
    }
    by_name.extend(by_path);
    by_name
}

fn plain(text: &str) -> String {
    let letters: String = text.nfd().filter(|c| !is_combining_mark(*c)).collect();
    letters.to_lowercase()
}

fn change(file: &Path, edit: impl FnOnce(&mut Vec<PathBuf>)) -> io::Result<()> {
    static CHANGING: Mutex<()> = Mutex::new(());
    let _changing = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut folders = read(file)?;
    edit(&mut folders);
    let folders: Vec<_> = folders
        .iter()
        .filter_map(|folder| folder.to_str())
        .collect();
    let bytes = serde_json::to_vec_pretty(&json!({ "folders": folders }))?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    board::write_file(file, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_opened_goes_first_and_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data/recent.json");
        let [one, two] = ["Año 1", "Two"].map(|name| dir.path().join(name));
        for folder in [&one, &two] {
            fs::create_dir(folder).unwrap();
        }
        assert!(read(&file).unwrap().is_empty());

        add(&file, &one, None).unwrap();
        add(&file, &two, None).unwrap();
        assert_eq!(read(&file).unwrap(), [two.clone(), one.clone()]);

        add(&file, &two.join("../Año 1/"), None).unwrap();
        assert_eq!(read(&file).unwrap().len(), 2);
        assert_eq!(read(&file).unwrap()[1], two);

        fs::remove_dir(&two).unwrap();
        add(&file, &one, None).unwrap();
        assert_eq!(read(&file).unwrap(), [one.clone(), two.clone()]);

        remove(&file, &one).unwrap();
        assert_eq!(read(&file).unwrap(), [two]);
        assert!(one.is_dir());
    }

    #[test]
    fn a_damaged_list_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("recent.json");
        for damaged in ["{", "[]", "{\"folders\": 3}", ""] {
            fs::write(&file, damaged).unwrap();
            assert!(read(&file).unwrap().is_empty());
        }
        add(&file, dir.path(), None).unwrap();
        assert_eq!(read(&file).unwrap(), [dir.path()]);
    }

    #[test]
    fn searching_ignores_accents_and_puts_names_first() {
        let folders = ["ideas/Story", "Daños/Two", "x/IDÉAS"].map(PathBuf::from);
        let found = |typed| search(&folders, typed, PathBuf::as_path);
        assert_eq!(found(""), [0, 1, 2]);
        assert_eq!(found(" ideas "), [2, 0]);
        assert_eq!(found("danos"), [1]);
        assert!(found("nothing").is_empty());
    }
}
