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

#[gpui_kit::test]
fn two_boards_can_have_the_same_title(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    for _ in 0..2 {
        new_board(TITLE, "enter", cx);
    }
    let folders = ["quien-mato-a-ana", "quien-mato-a-ana-2"];
    let cards = board::read(dir.path()).unwrap();
    for folder in folders {
        let card = cards.iter().find(|card| card.name == folder).unwrap();
        assert_eq!(card.title(), TITLE);
    }
    visit(&boards, &[folders[1]], cx);
    assert_eq!(trail(&boards, cx), [TITLE]);
}

#[gpui_kit::test]
fn a_new_title_is_shown_at_once_in_the_path_of_what_is_inside(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    write_title(&dir.path().join("Menu/hot"), "Hot!");
    visit(&boards, &["Menu", "hot"], cx);
    visit(&boards, &[], cx);
    for _ in 0..2 {
        click_board_name(&boards, "Menu", cx);
    }
    wait_for_double_click(cx);
    cx.simulate_input("Menu?");
    keys("enter", cx);
    let path = ["menu".to_string(), "hot".into()];
    boards.read_with(cx, |boards, cx| {
        let hot = &boards.visited[&dir.path().join("menu/hot")].read(cx);
        assert_eq!(hot.title_above(&path[..1]), Some("Menu?"));
        assert_eq!(hot.title_above(&path), Some("Hot!"));
    });
}

#[gpui_kit::test]
fn a_title_comes_back_even_if_its_folder_was_taken(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    for _ in 0..2 {
        click_board_name(&boards, "Menu", cx);
    }
    wait_for_double_click(cx);
    cx.simulate_input("Food");
    keys("enter", cx);
    fs::create_dir(dir.path().join("Menu")).unwrap();
    keys("secondary-z", cx);
    let cards = board::read(dir.path()).unwrap();
    let menu = cards.iter().find(|card| card.name == "menu-2").unwrap();
    assert_eq!(menu.title(), "Menu");
    assert!(dir.path().join("menu-2/Drinks.md").exists());
    keys("secondary-y", cx);
    assert!(dir.path().join("food/Drinks.md").exists());
}

fn has(dir: &TempDir, file: &str, text: &str) -> bool {
    let read = fs::read_to_string(dir.path().join(file));
    read.is_ok_and(|read| read.contains(text))
}

fn watch(boards: &Entity<Boards>, dir: &TempDir, cx: &mut VisualTestContext) {
    cx.executor().allow_parking();
    boards.update_in(cx, |boards, window, cx| boards.watch(window, cx));
    until("the boards have an ID", cx, |_| {
        has(dir, "Menu/board.json", "\"id\"") && board::is_settled(dir.path())
    });
}

#[gpui_kit::test]
fn the_open_board_follows_its_folder(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    watch(&boards, &dir, cx);
    enter(&boards, "Menu", cx);
    drag(&boards, "Drinks.md", (30., 10.), cx);
    settle(cx);
    let drinks = spot(&boards, "Drinks.md", cx);
    enter(&boards, "Drinks.md", cx);
    cx.simulate_input("cold ");
    settle(cx);

    fs::rename(dir.path().join("Menu"), dir.path().join("Food")).unwrap();
    until("the board follows", cx, |cx| {
        assert_eq!(problem(&boards, cx), None);
        path(&boards, cx) == "Food"
    });
    cx.simulate_input("fresh ");
    keys("escape", cx);
    until("the text is saved", cx, |_| {
        has(&dir, "Food/Drinks.md", "cold fresh ")
    });
    assert!(!dir.path().join("Menu").exists());
    assert_eq!(spot(&boards, "Drinks.md", cx), drinks);
    boards.read_with(cx, |boards, _| {
        assert_eq!(boards.viewed[0], ["Food"]);
        assert!(!boards.viewed.contains(&vec!["Menu".to_string()]));
    });
}

#[gpui_kit::test]
fn a_board_renamed_outside_keeps_its_place_and_can_be_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    watch(&boards, &dir, cx);
    let start = spot(&boards, "Menu", cx);
    drag(&boards, "Menu", (30., 0.), cx);
    settle(cx);
    fs::rename(dir.path().join("Menu"), dir.path().join("Food")).unwrap();
    until("the board follows", cx, |cx| {
        names(&boards, cx).contains(&"Food".into()) && has(&dir, "board.json", "\"Food\"")
    });
    until("nothing is left to do", cx, |cx| {
        !names(&boards, cx).contains(&"Menu".into()) && board::is_settled(dir.path())
    });
    assert_eq!(spot(&boards, "Food", cx), (start.0 + 30., start.1));
    keys("secondary-z", cx);
    assert_eq!(spot(&boards, "Food", cx), start);
}

#[gpui_kit::test]
fn a_board_with_any_title_can_have_a_shortcut(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    new_board(TITLE, "enter", cx);
    select(&boards, &["quien-mato-a-ana"], cx);
    use_tool("More options", cx);
    press("Create a Shortcut to This Board", cx);
    assert!(has(
        &dir,
        "quien-mato-a-ana.shortcut",
        "Board=quien-mato-a-ana\n"
    ));
}

#[gpui_kit::test]
fn a_board_entered_from_a_shortcut_keeps_its_picture_when_moved(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &["Menu"], cx);
    use_tool("More options", cx);
    press("Create a Shortcut to This Board", cx);
    fs::create_dir(dir.path().join("Box")).unwrap();
    watch(&boards, &dir, cx);
    drag(&boards, "Menu.shortcut", (200., 200.), cx);
    settle(cx);
    enter(&boards, "Menu.shortcut", cx);
    let has_picture = |cx: &mut VisualTestContext| {
        boards.read_with(cx, |boards, cx| {
            boards.crumbs(1., cx).last().unwrap().is_some()
        })
    };
    assert!(has_picture(cx));
    fs::rename(dir.path().join("Menu"), dir.path().join("Box/Menu")).unwrap();
    until("the board follows", cx, |cx| {
        boards.read_with(cx, |boards, _| boards.path == ["Box", "Menu"])
    });
    assert!(has_picture(cx));
}
