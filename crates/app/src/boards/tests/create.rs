use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn the_image_tool_adds_what_was_chosen_in_the_middle(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let outside = tempfile::tempdir().unwrap();
    let photo = outside.path().join("photo.png");
    image::RgbImage::new(60, 40).save(&photo).unwrap();
    let at = tool("Upload", cx);
    cx.simulate_click(at, Modifiers::default());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.multiple && options.files && !options.directories);
        Some(vec![photo.clone()])
    });
    settle(cx);
    assert!(dir.path().join("photo.png").exists());
    let center = boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => {
            let canvas = canvas.read(cx);
            canvas.center() - canvas.grip("photo.png") + point(px(10.), px(10.))
        }
        Page::Problem(problem) => panic!("{problem}"),
    });
    assert!(
        (center - point(px(150.), px(40.))).magnitude() < 1.5,
        "{center:?}"
    );
}

#[gpui_kit::test]
fn a_heading_is_dropped_and_ready_to_write(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    use_tool("More", cx);
    let to = point(px(400.), px(300.));
    drag_tool("Heading", to, cx);
    settle(cx);
    cx.simulate_input("Plans");
    keys("escape", cx);
    settle(cx);
    let text = fs::read_to_string(dir.path().join("Heading.md")).unwrap();
    assert_eq!(text, "Plans");
    let cards = board::read(dir.path()).unwrap();
    let heading = cards.iter().find(|card| card.name == "Heading.md").unwrap();
    assert_eq!(heading.style, Some(board::Style::Heading));
    assert!(!has_tool("Heading", cx));
    keys("secondary-z", cx);
    assert!(!names(&boards, cx).contains(&"Heading.md".to_string()));
}

#[gpui_kit::test]
fn a_swatch_is_created_from_a_hex_code_and_changed(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let text = || fs::read_to_string(dir.path().join("Color.md")).unwrap();
    use_tool("More", cx);
    use_tool("Color", cx);
    assert_eq!(text(), "#A9CDF0\n");
    assert!(has_tool("Teal", cx) && !has_tool("No color", cx));
    cx.simulate_input("#ff8800");
    keys("enter", cx);
    assert_eq!(text(), "#FF8800\n");
    assert!(!has_tool("Teal", cx));

    double_click(&boards, "Color.md", cx);
    press("Teal", cx);
    assert_eq!(text(), "#62DBC8\n");
    keys("escape", cx);
    keys("secondary-z secondary-z", cx);
    assert_eq!(text(), "#A9CDF0\n");
    keys("secondary-y", cx);
    assert_eq!(text(), "#FF8800\n");

    fs::write(dir.path().join("Color.md"), "#123456").unwrap();
    keys("secondary-z", cx);
    assert_eq!(text(), "#123456");
    assert!(notice(&boards, cx).unwrap().contains("another program"));
}

#[gpui_kit::test]
fn a_note_is_dropped_where_it_is_seen_and_ready_to_write(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = shown(&boards, cx);
    let at = point(px(700.), px(620.));
    drag_tool("Note", at, cx);
    cx.simulate_input("Buy ñ");
    cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
    settle(cx);

    assert_eq!(
        fs::read_to_string(dir.path().join("Note.md")).unwrap(),
        "Buy ñ"
    );
    let corner = before.0.corner;
    let expected = (corner.x + 700. - 73. - 150., corner.y + 620. - 80. - 30.);
    assert_eq!(spot(&boards, "Note.md", cx), expected);
    let cards = board::read(dir.path()).unwrap();
    let note = cards.iter().find(|card| card.name == "Note.md").unwrap();
    assert_eq!((note.position, note.width), (Some(expected), Some(300.)));

    drag(&boards, "Note.md", (10., 5.), cx);
    settle(cx);
    assert_eq!(
        spot(&boards, "Note.md", cx),
        (snap(expected.0 + 10.), snap(expected.1 + 5.))
    );
    assert_eq!(shown(&boards, cx).1.len(), before.1.len() + 1);
}

#[gpui_kit::test]
fn a_click_creates_in_the_middle_and_a_drop_outside_does_nothing(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let count = names(&boards, cx).len();
    let at = tool("Board", cx);
    drag_tool("Board", at + point(px(0.), px(200.)), cx);
    drag_tool("Note", point(px(500.), px(20.)), cx);
    assert_eq!(names(&boards, cx).len(), count);

    for _ in 0..2 {
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }
    assert_eq!(names(&boards, cx)[count..], ["untitled", "untitled-2"]);
    assert!(dir.path().join("untitled-2").is_dir());
    cx.simulate_keystrokes("enter");
    enter(&boards, "untitled-2", cx);
    assert_eq!(path(&boards, cx), "untitled-2");
}

#[gpui_kit::test]
fn leaving_at_once_does_not_lose_a_new_note(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let from = tool("Note", cx);
    cx.update(|window, cx| window.drag(from, point(px(700.), px(620.)), cx));
    double_click(&boards, "Menu", cx);
    settle(cx);
    assert_eq!(path(&boards, cx), "Menu");
    cx.simulate_input("lost?");
    settle(cx);
    assert_eq!(fs::read_to_string(dir.path().join("Note.md")).unwrap(), "");
    go_home(cx);
    settle(cx);
    assert_eq!(
        names(&boards, cx)
            .iter()
            .filter(|name| *name == "Note.md")
            .count(),
        1
    );
}

#[gpui_kit::test]
fn a_new_board_asks_for_its_name(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    drag_tool("Board", point(px(700.), px(620.)), cx);
    cx.simulate_input("Música y luces");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(dir.path().join("musica-y-luces").is_dir());
    assert!(!dir.path().join("untitled").exists());

    enter(&boards, "musica-y-luces", cx);
    assert_eq!(path(&boards, cx), "musica-y-luces");
    go_home(cx);
    settle(cx);

    drag_tool("Board", point(px(700.), px(420.)), cx);
    cx.simulate_input("what");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(dir.path().join("untitled").is_dir() && !dir.path().join("what").exists());
}
