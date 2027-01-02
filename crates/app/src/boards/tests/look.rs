use std::prelude::v1::test;

use super::*;

fn look_of(dir: &TempDir, name: &str) -> (Option<String>, Option<u32>) {
    let mut cards = board::read(dir.path()).unwrap().into_iter();
    let card = cards.find(|card| card.name == name).unwrap();
    let place = board::Place::of(&card);
    (place.icon, place.color)
}

#[gpui_kit::test]
fn a_new_board_gets_a_look_with_its_first_name(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    new_board("M\u{fa}sica", "enter", cx);
    let look = look_of(&dir, "musica");
    assert_eq!(look.0.as_deref(), Some("music-notes"));
    assert!(look.1.is_some());
    let named = layout(&dir);

    keys("secondary-z", cx);
    assert_eq!(look_of(&dir, "untitled"), (None, None));
    keys("secondary-y", cx);
    assert_eq!(layout(&dir), named);

    click_board_name(&boards, "musica", cx);
    wait_for_double_click(cx);
    cx.simulate_input("Food");
    keys("enter", cx);
    assert_eq!(look_of(&dir, "food"), look);
}

#[gpui_kit::test]
fn only_escape_leaves_a_new_board_without_a_look(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    drag_tool("Board", point(px(700.), px(620.)), cx);
    let created = layout(&dir);
    keys("enter", cx);
    let look = look_of(&dir, "untitled");
    assert!(look.0.is_some() && look.1.is_some());
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), created);
    keys("secondary-z", cx);
    assert!(!dir.path().join("untitled").exists());

    new_board("what", "escape", cx);
    assert_eq!(look_of(&dir, "untitled"), (None, None));
    click_board_name(&boards, "untitled", cx);
    wait_for_double_click(cx);
    cx.simulate_input("Food");
    keys("enter", cx);
    assert_eq!(look_of(&dir, "food"), (None, None));
}

#[gpui_kit::test]
fn a_refused_first_name_can_be_tried_again(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    drag_tool("Board", point(px(700.), px(620.)), cx);
    let inside = dir.path().join("untitled/board.json");
    let whole = fs::read(&inside).unwrap();
    fs::write(&inside, "{").unwrap();
    cx.simulate_input("Menu");
    keys("enter", cx);
    assert!(notice(&boards, cx).unwrap().contains("damaged"));
    assert_eq!(look_of(&dir, "untitled"), (None, None));
    fs::write(&inside, whole).unwrap();
    click_board_name(&boards, "untitled", cx);
    wait_for_double_click(cx);
    cx.simulate_input("Food");
    keys("enter", cx);
    assert_eq!(look_of(&dir, "food").0.as_deref(), Some("fork-knife"));
}

#[gpui_kit::test]
fn a_board_takes_any_title(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::write(dir.path().join("Way.shortcut"), "Board=Menu\n").unwrap();
    for (folder, typed, next) in [
        ("Menu", "a/b: ¿what?", "a-b-what"),
        ("a-b-what", "Welcome", "welcome"),
        ("welcome", "???", "board"),
    ] {
        for _ in 0..2 {
            click_board_name(&boards, folder, cx);
        }
        wait_for_double_click(cx);
        cx.simulate_input(typed);
        keys("enter", cx);
        assert_eq!(notice(&boards, cx), None);
        assert!(names(&boards, cx).contains(&next.into()));
        let cards = board::read(dir.path()).unwrap();
        let card = cards.iter().find(|card| card.name == next).unwrap();
        assert_eq!(card.title(), typed);
    }
    let way = || fs::read_to_string(dir.path().join("Way.shortcut")).unwrap();
    assert_eq!(way(), "Board=board\n");
    keys("secondary-z", cx);
    keys("secondary-z", cx);
    keys("secondary-z", cx);
    assert!(dir.path().join("Menu/Drinks.md").exists());
    assert!(names(&boards, cx).contains(&"Menu".into()));
    assert_eq!(way(), "Board=Menu\n");
}

fn look_of_menu(dir: &TempDir) -> (Option<u32>, Option<String>) {
    let place = board::Place::of(&menu(dir));
    (place.color, place.icon)
}

#[gpui_kit::test]
fn a_board_takes_a_color_and_an_icon_and_they_are_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = look_of_menu(&dir);
    select(&boards, &["Menu"], cx);
    use_tool("Color", cx);
    press("Teal", cx);
    assert_eq!(look_of_menu(&dir), (Some(0x62dbc8), before.1.clone()));

    use_tool("Icon", cx);
    press("text:MEN", cx);
    assert_eq!(look_of_menu(&dir).1.as_deref(), Some("text:MEN"));
    press("Letters & numbers", cx);
    press("text:7", cx);
    assert_eq!(look_of_menu(&dir).1.as_deref(), Some("text:7"));
    use_tool("Icon", cx);
    use_tool("Icon", cx);
    cx.simulate_input("stew");
    press("cooking-pot", cx);
    let after = (Some(0x62dbc8), Some("cooking-pot".into()));
    assert_eq!(look_of_menu(&dir), after);

    for _ in 0..4 {
        keys("secondary-z", cx);
    }
    assert_eq!(look_of_menu(&dir), before);
    for _ in 0..4 {
        keys("secondary-y", cx);
    }
    assert_eq!(look_of_menu(&dir), after);
}

#[gpui_kit::test]
fn a_cover_is_set_removed_and_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let outside = tempfile::tempdir().unwrap();
    let photo = outside.path().join("Photo.PNG");
    image::RgbImage::new(90, 30).save(&photo).unwrap();
    let cover = || match menu(&dir).content {
        board::Content::Board(board) => board.cover.map(|cover| cover.file),
        _ => None,
    };
    let png = Some(".portada.png".to_string());
    let pick = |file: PathBuf, cx: &mut VisualTestContext| {
        use_tool("Icon", cx);
        press("Upload an image", cx);
        press("Upload image", cx);
        cx.simulate_path_prompt_response(|_| Some(vec![file]));
        settle(cx);
    };
    select(&boards, &["Menu"], cx);
    pick(photo.clone(), cx);
    assert_eq!(cover(), png);
    assert!(has_tool("Remove image", cx));
    use_tool("Icon", cx);

    let text = outside.path().join("Text.png");
    fs::write(&text, "text").unwrap();
    let notice = |cx: &mut VisualTestContext| {
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).notice(),
            Page::Problem(_) => None,
        })
    };
    pick(text, cx);
    assert_eq!(cover(), png);
    assert!(notice(cx).unwrap().contains("Text.png"));
    use_tool("Icon", cx);
    pick(photo.clone(), cx);
    assert_eq!(notice(cx), None);

    keys("secondary-z", cx);
    assert_eq!(cover(), None);
    keys("secondary-y", cx);
    assert_eq!(cover(), png);
    press("Remove image", cx);
    assert_eq!(cover(), None);
    assert!(!has_tool("Remove image", cx));
    keys("secondary-z", cx);
    assert_eq!(cover(), png);
    let saved = fs::read(dir.path().join("Menu/.portada.png")).unwrap();
    assert_eq!(saved, fs::read(&photo).unwrap());
    keys("secondary-z", cx);
    assert_eq!(cover(), None);
    keys("secondary-y", cx);
    assert_eq!(cover(), png);

    fs::write(dir.path().join("Menu/.portada.png"), "theirs").unwrap();
    keys("secondary-z", cx);
    let left = fs::read(dir.path().join("Menu/.portada.png")).unwrap();
    assert_eq!(left, b"theirs");
    assert!(fs::exists(&photo).unwrap());
}

#[gpui_kit::test]
fn the_path_shows_the_look_of_each_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let crumbs = |cx: &mut VisualTestContext| {
        boards.read_with(cx, |boards, cx| {
            let crumbs = boards.crumbs(1.0, cx).into_iter().flatten();
            let look = |crumb: Crumb| (crumb.color, crumb.want.is_some());
            crumbs.map(look).collect::<Vec<_>>()
        })
    };
    assert!(crumbs(cx).is_empty());
    select(&boards, &["Menu"], cx);
    use_tool("Color", cx);
    press("Teal", cx);
    fs::create_dir(dir.path().join("Menu/Deep")).unwrap();
    write_position(&dir.path().join("Menu"), "Deep", 400);
    let cover = dir.path().join("Menu/Deep/.portada.png");
    image::RgbImage::new(30, 30).save(cover).unwrap();
    enter(&boards, "Menu", cx);
    assert_eq!(crumbs(cx), [(0x62dbc8, false)]);
    enter(&boards, "Deep", cx);
    assert_eq!(crumbs(cx), [(0x62dbc8, false), (0xa6dba0, true)]);
}

#[gpui_kit::test]
fn only_boards_take_an_icon(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    select(&boards, &["Menu"], cx);
    use_tool("Icon", cx);
    assert!(has_tool("Recommended", cx));
    keys("escape", cx);
    assert!(!has_tool("Recommended", cx) && has_tool("Icon", cx));
    select(&boards, &["Menu", "Welcome.md"], cx);
    assert!(!has_tool("Icon", cx) && has_tool("Color", cx));
    select(&boards, &["Welcome.md"], cx);
    assert!(!has_tool("Icon", cx));
}

#[gpui_kit::test]
fn a_long_name_is_shown_and_edited_whole(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let long = "Menu for the summer garden party";
    let folder = long.to_lowercase().replace(' ', "-");
    let start = |boards: &Entity<Boards>, name: &str, x: f32, cx: &mut VisualTestContext| {
        for _ in 0..2 {
            let at = grip(boards, name, cx) + point(px(x - 62.), px(54.));
            cx.simulate_click(at, Modifiers::default());
            settle(cx);
            wait_for_double_click(cx);
        }
    };
    let field = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find("board-name").bounds()
        })
    };
    start(&boards, "Menu", 62., cx);
    let short = field(cx);
    cx.simulate_input(long);
    let whole = field(cx);
    assert!(short.size.width < px(144.) && whole.size.width > px(144.));
    assert!((whole.center().x - short.center().x).abs() < px(1.));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(dir.path().join(&folder).is_dir());

    cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
    settle(cx);
    start(&boards, &folder, 144., cx);
    assert_eq!(field(cx).size.width, whole.size.width);
}
