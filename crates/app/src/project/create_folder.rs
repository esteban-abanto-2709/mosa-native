use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub fn new_folder(parent: &Path, typed: &str) -> Result<PathBuf, &'static str> {
    if typed.trim().is_empty() {
        return Err("Write a name for the project.");
    }
    let Some(name) = board::clean_name(typed) else {
        return Err("A name can't start or end with a dot or have \\ / : * ? \" < > |");
    };
    Ok(parent.join(name))
}

pub fn create_folder(parent: &Path, typed: &str) -> Result<PathBuf, &'static str> {
    let folder = new_folder(parent, typed)?;
    match fs::create_dir(&folder) {
        Ok(()) => Ok(folder),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            Err("Something with that name already exists there.")
        }
        Err(_) => Err("The project can't be created in that location."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_created_only_with_a_good_name() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("Story")).unwrap();
        fs::write(dir.path().join("Story/Note.md"), "text").unwrap();
        for name in [
            "", "  ", "a/b", "a\\b", "a:b", "..", ".hidden", "end.", "Story",
        ] {
            assert!(create_folder(dir.path(), name).is_err(), "{name}");
        }
        assert!(create_folder(&dir.path().join("gone"), "New").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(dir.path().join("Story/Note.md").exists());

        let typed = " Diseño de niveles ";
        let expected = new_folder(dir.path(), typed).unwrap();
        assert!(!expected.exists());
        let created = create_folder(dir.path(), typed).unwrap();
        assert_eq!(created, expected);
        assert_eq!(created, dir.path().join("Diseño de niveles"));
        assert!(created.is_dir());
    }
}
