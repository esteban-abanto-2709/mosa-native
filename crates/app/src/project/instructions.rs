use std::env::{self, consts::EXE_SUFFIX};
use std::fs;
use std::io;
use std::path::Path;

const TEXT: &str = include_str!("instructions.md");
const FOLDER: &str = ".claude/rules";
const FILE: &str = "mosa-native.md";

pub fn write(project: &Path) -> io::Result<()> {
    let app = env::current_exe()?;
    let command = app.with_file_name(format!("mosa{EXE_SUFFIX}"));
    let command = if command.is_file() { command } else { app };
    let mut command = command.display().to_string();
    if cfg!(windows) {
        command = command.replace('\\', "/");
    }
    let text = TEXT.replace("{{mosa}}", &command);

    let folder = project.join(FOLDER);
    let file = folder.join(FILE);
    if fs::read(&file).is_ok_and(|bytes| bytes == text.as_bytes()) {
        return Ok(());
    }
    fs::create_dir_all(&folder)?;
    board::write_file(&file, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_instructions_are_kept_up_to_date_and_nothing_else_changes() {
        let dir = tempfile::tempdir().unwrap();
        let rules = dir.path().join(FOLDER);
        let file = rules.join(FILE);
        write(dir.path()).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(!text.contains("{{"));
        assert!(board::read(dir.path()).unwrap().is_empty());

        let others = [dir.path().join(".claude/CLAUDE.md"), rules.join("mosa.md")];
        for other in &others {
            fs::write(other, "mine").unwrap();
        }
        fs::write(&file, "old").unwrap();
        write(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        for other in &others {
            assert_eq!(fs::read_to_string(other).unwrap(), "mine");
        }
        assert_eq!(fs::read_dir(&rules).unwrap().count(), 2);

        let written = || fs::metadata(&file).unwrap().modified().unwrap();
        let before = written();
        write(dir.path()).unwrap();
        assert_eq!(written(), before);
    }

    #[test]
    fn the_examples_work_in_the_app() {
        let mut blocks = TEXT.split("```json\n").skip(1);
        let mut example = || blocks.next().unwrap().split("```").next().unwrap();
        let (layout, deleted) = (example(), example());
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        fs::write(home.join("board.json"), layout).unwrap();
        fs::write(home.join("The old lighthouse.md"), "Text").unwrap();
        fs::create_dir(home.join("characters")).unwrap();
        let cards = board::read(home).unwrap();
        assert_eq!(cards.len(), 2);
        assert!(cards.iter().all(|card| card.position.is_some()));

        let id = "1767000000000-a1b2c3d4";
        let holder = home.join(".mosa/trash").join(id);
        fs::create_dir_all(&holder).unwrap();
        fs::write(holder.join("The old lighthouse.md"), "Text").unwrap();
        fs::write(home.join(".mosa/trash/index.json"), format!("[{deleted}]")).unwrap();
        assert!(board::read_trash(home).unwrap()[0].deleted_at.is_some());
        board::restore(home, id).unwrap();
        let card = &board::read(&home.join("characters")).unwrap()[0];
        assert_eq!((card.position, card.width), (Some((0.0, 0.0)), Some(300.0)));
    }
}
