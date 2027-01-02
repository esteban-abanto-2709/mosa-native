use std::fs::File;
use std::path::Path;

use crate::Error;
use crate::project::make_folder;

const FILE: &str = ".mosa/lock";

#[must_use]
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

pub fn lock(root: &Path) -> Result<Lock, Error> {
    make_folder(root)?;
    let mut options = File::options();
    let file = options.write(true).create(true).truncate(false);
    let file = file.open(root.join(FILE))?;
    file.lock()?;
    Ok(Lock { _file: file })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;
    use std::{env, thread};

    use super::*;
    use crate::{Move, create_note, read, save_moves};

    const PROJECT: &str = "MOSA_TEST_PROJECT";
    const NOTES: i64 = 25;

    fn move_all(root: &Path, prefix: &str) {
        for x in 1..=NOTES {
            let _lock = lock(root).unwrap();
            let name = format!("{prefix}{x}.md");
            let moved = Move {
                name,
                x,
                ..Move::default()
            };
            save_moves(root, &[moved]).unwrap();
        }
    }

    #[test]
    fn the_other_process_moves_its_cards() {
        if let Some(root) = env::var_os(PROJECT) {
            move_all(&PathBuf::from(root), "b");
        }
    }

    #[test]
    fn two_processes_never_lose_the_changes_of_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for x in 1..=NOTES {
            for prefix in ["a", "b"] {
                std::fs::write(root.join(format!("{prefix}{x}.md")), "Text").unwrap();
            }
        }
        let mut other = Command::new(env::current_exe().unwrap())
            .args(["--exact", "lock::tests::the_other_process_moves_its_cards"])
            .env(PROJECT, root)
            .spawn()
            .unwrap();
        move_all(root, "a");
        assert!(other.wait().unwrap().success());
        let cards = read(root).unwrap();
        assert_eq!(cards.len() as i64, NOTES * 2);
        for card in cards {
            let x: f64 = card.name[1..].trim_end_matches(".md").parse().unwrap();
            assert_eq!(card.position, Some((x, 0.0)), "{}", card.name);
        }
    }

    #[test]
    fn a_change_waits_until_the_lock_is_free() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let held = lock(&root).unwrap();
        let waiting = thread::spawn({
            let root = root.clone();
            move || {
                let _lock = lock(&root).unwrap();
                read(&root).unwrap().len()
            }
        });
        create_note(&root, "Text", 0, 0).unwrap();
        drop(held);
        assert_eq!(waiting.join().unwrap(), 1);
    }

    #[test]
    fn a_folder_that_is_gone_is_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("Gone");
        assert!(lock(&gone).is_err());
        assert!(!gone.exists());
    }
}
