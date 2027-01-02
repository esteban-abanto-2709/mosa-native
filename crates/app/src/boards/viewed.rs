use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};

pub const FILE: &str = "viewed.json";
const MOST: usize = 50;

pub type Viewed = Vec<Vec<String>>;

pub fn add(viewed: &mut Viewed, path: &[String]) {
    viewed.retain(|other| other != path);
    viewed.insert(0, path.into());
    viewed.truncate(MOST);
}

pub fn read(file: &Path, project: &Path) -> Viewed {
    let saved = read_all(file).unwrap_or_default();
    let boards = saved.get(&*project.to_string_lossy());
    boards
        .and_then(|boards| serde_json::from_value(boards.clone()).ok())
        .unwrap_or_default()
}

pub fn save(file: &Path, project: &Path, viewed: &Viewed) -> io::Result<()> {
    static SAVING: Mutex<()> = Mutex::new(());
    let _saving = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut saved = read_all(file)?;
    saved.insert(project.to_string_lossy().into(), viewed.clone().into());
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    board::write_file(file, &serde_json::to_vec_pretty(&saved)?)
}

fn read_all(file: &Path) -> io::Result<Map<String, Value>> {
    match fs::read(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Map::new()),
        bytes => Ok(serde_json::from_slice(&bytes?).unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_remembers_its_boards() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data").join(FILE);
        let [one, two] = ["One", "Two"].map(|name| dir.path().join(name));
        let menu = vec!["Menu".to_string()];
        assert!(read(&file, &one).is_empty());

        let mut viewed = Viewed::new();
        for path in [&menu[..], &[], &menu] {
            add(&mut viewed, path);
        }
        assert_eq!(viewed, [menu.clone(), vec![]]);
        save(&file, &one, &viewed).unwrap();
        save(&file, &two, &vec![vec![]]).unwrap();
        assert_eq!(read(&file, &one), viewed);
        assert_eq!(read(&file, &two), [Vec::<String>::new()]);

        for number in 0..MOST {
            add(&mut viewed, &[number.to_string()]);
        }
        assert_eq!((viewed.len(), &viewed[0][0][..]), (MOST, "49"));
    }

    #[test]
    fn a_damaged_file_starts_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE);
        for damaged in ["{", "[]", ""] {
            fs::write(&file, damaged).unwrap();
            assert!(read(&file, dir.path()).is_empty());
        }
        save(&file, dir.path(), &vec![vec![]]).unwrap();
        assert_eq!(read(&file, dir.path()).len(), 1);
    }
}
