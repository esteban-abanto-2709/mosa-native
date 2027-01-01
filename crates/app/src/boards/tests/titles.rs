use std::prelude::v1::test;

use super::*;

const TITLE: &str = "¿Quién mató a Ana?";

fn write_title(folder: &Path, title: &str) {
    fs::create_dir_all(folder).unwrap();
    let layout = format!("{{ \"title\": \"{title}\" }}\n");
    fs::write(folder.join("board.json"), layout).unwrap();
}

fn visit(boards: &Entity<Boards>, path: &[&str], cx: &mut VisualTestContext) {
    let path = path.iter().map(|name| name.to_string()).collect();
    boards.update_in(cx, |boards, window, cx| boards.go(path, window, cx));
    settle(cx);
}

fn trail(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    boards.read_with(cx, |boards, cx| {
        let levels = boards.level().trail().into_iter();
        levels.map(|level| boards.title(&level.path, cx)).collect()
    })
}

#[gpui_kit::test]
fn the_path_shows_titles_also_of_boards_never_visited(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    write_title(&dir.path().join("ana"), TITLE);
    write_title(&dir.path().join("ana/clues"), "Clues: all");
    visit(&boards, &["ana", "clues"], cx);
    assert_eq!(trail(&boards, cx), [TITLE, "Clues: all"]);

    write_title(&dir.path().join("ana"), "Ana");
    look(&boards, cx);
    wait(cx);
    assert_eq!(trail(&boards, cx), ["Ana", "Clues: all"]);

    fs::remove_dir_all(dir.path().join("ana/clues")).unwrap();
    visit(&boards, &["ana"], cx);
    visit(&boards, &["ana", "clues"], cx);
    assert!(problem(&boards, cx).is_some());
    assert_eq!(trail(&boards, cx)[0], "Ana");
}
