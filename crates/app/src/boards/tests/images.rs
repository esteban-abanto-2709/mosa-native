use std::prelude::v1::test;

use super::*;

fn open_lantern(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
    enter(boards, "Lantern.svg", cx);
    settle(cx);
}

fn add_photo(
    dir: &TempDir,
    name: &str,
    (width, height): (u32, u32),
    (x, y): (i64, i64),
    boards: &Entity<Boards>,
    cx: &mut VisualTestContext,
) {
    let photo = image::RgbImage::new(width, height);
    photo.save(dir.path().join(name)).unwrap();
    let moved = board::Move {
        name: name.into(),
        x,
        y,
        ..Default::default()
    };
    board::save_moves(dir.path(), &[moved]).unwrap();
    look(boards, cx);
    wait(cx);
}

fn is_viewing(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
    settle(cx);
    boards.read_with(cx, |boards, _| boards.viewer.is_some())
}

#[gpui_kit::test]
fn an_image_opens_large_and_the_board_stays_as_it_was(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    scroll(point(px(300.), px(300.)), -40., true, cx);
    let at = grip(&boards, "Lantern.svg", cx);
    cx.simulate_click(at, Modifiers::default());
    assert!(!is_viewing(&boards, cx));
    drag(&boards, "Lantern.svg", (30., 10.), cx);
    assert!(!is_viewing(&boards, cx));
    let before = shown(&boards, cx);

    open_lantern(&boards, cx);
    assert!(is_viewing(&boards, cx));
    let area = cx.update(|window, _| window.find("large-image").bounds());
    let size = cx.update(|window, _| window.viewport_size());
    assert!(area.size.width > px(300.) || area.size.height > px(300.));
    assert!((area.center().x - size.width / 2.).abs() < px(1.));
    assert!(area.top() >= px(47.) && area.bottom() <= size.height - px(79.));
    for control in [true, false] {
        scroll(point(px(200.), px(200.)), -60., control, cx);
    }
    cx.simulate_keystrokes("delete right");
    cx.simulate_click(area.center(), Modifiers::default());
    assert!(is_viewing(&boards, cx));
    assert_eq!(shown(&boards, cx), before);

    cx.simulate_keystrokes("escape");
    assert!(!is_viewing(&boards, cx));
    assert_eq!(shown(&boards, cx), before);
    open_lantern(&boards, cx);
    cx.simulate_click(point(px(10.), px(300.)), Modifiers::default());
    assert!(!is_viewing(&boards, cx));
    assert_eq!(shown(&boards, cx), before);
    cx.simulate_keystrokes("right");
    assert_ne!(shown(&boards, cx), before);
}

#[gpui_kit::test]
fn the_large_image_zooms_and_moves(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    add_photo(&dir, "photo.png", (1200, 900), (300, 600), &boards, cx);
    enter(&boards, "photo.png", cx);
    let before = shown(&boards, cx);
    let area =
        |cx: &mut VisualTestContext| cx.update(|window, _| window.find("large-image").bounds());
    let click = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    };
    let fitted = area(cx);
    let middle = fitted.center();
    let pull = |cx: &mut VisualTestContext| {
        let to = middle + point(px(40.), px(30.));
        cx.update(|window, cx| window.drag(middle, to, cx));
        settle(cx);
    };
    pull(cx);
    assert_eq!(area(cx), fitted);

    for _ in 0..4 {
        scroll(middle, 200., false, cx);
    }
    let zoomed = area(cx);
    assert!(zoomed.size.width > fitted.size.width * 4.);
    pull(cx);
    let moved = area(cx);
    assert!((moved.left() - zoomed.left() - px(40.)).abs() < px(1.));
    assert!((moved.top() - zoomed.top() - px(30.)).abs() < px(1.));
    assert!(is_viewing(&boards, cx));

    click("fit", cx);
    assert_eq!(area(cx), fitted);
    click("zoom-in", cx);
    assert!(area(cx).size.width > fitted.size.width * 1.4);
    click("zoom-out", cx);
    assert_eq!(area(cx), fitted);
    scroll(middle, 200., true, cx);
    assert!(area(cx).size.width > fitted.size.width);
    click("real-size", cx);
    assert_eq!(area(cx), fitted);
    assert_eq!(shown(&boards, cx), before);
}

#[gpui_kit::test]
fn the_arrows_go_through_the_images(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    add_photo(&dir, "last.png", (40, 30), (100, 700), &boards, cx);
    add_photo(&dir, "first.png", (40, 30), (100, -9000), &boards, cx);
    fs::write(dir.path().join("Broken.png"), "not an image").unwrap();
    look(&boards, cx);
    wait(cx);
    let before = shown(&boards, cx);
    enter(&boards, "last.png", cx);
    let name = |cx: &mut VisualTestContext| {
        settle(cx);
        boards.read_with(cx, |boards, cx| {
            boards.viewer.as_ref().unwrap().read(cx).name().to_string()
        })
    };
    assert_eq!(name(cx), "last.png");
    let steps = [
        ("right", "last.png"),
        ("left", "Lantern.svg"),
        ("left", "first.png"),
        ("left", "first.png"),
        ("right", "Lantern.svg"),
    ];
    cx.update(|window, cx| window.click("zoom-in", cx));
    for (key, shown) in steps {
        cx.simulate_keystrokes(key);
        assert_eq!(name(cx), shown);
    }
    boards.read_with(cx, |boards, cx| {
        assert!(!boards.viewer.as_ref().unwrap().read(cx).is_zoomed());
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(shown(&boards, cx), before);
}

#[gpui_kit::test]
fn the_large_image_closes_when_its_file_is_gone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    settle(cx);
    open_lantern(&boards, cx);
    fs::remove_file(dir.path().join("Lantern.svg")).unwrap();
    look(&boards, cx);
    wait(cx);
    assert!(!is_viewing(&boards, cx));
}

#[gpui_kit::test]
fn a_small_image_keeps_its_size(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    add_photo(&dir, "icon.png", (60, 40), (300, 600), &boards, cx);
    enter(&boards, "icon.png", cx);
    settle(cx);
    let (area, pixels) = cx.update(|window, _| {
        let area = window.find("large-image").bounds();
        (area, window.scale_factor())
    });
    assert_eq!(area.size.width * pixels, px(60.));
    assert_eq!(area.size.height * pixels, px(40.));
}

fn lantern(dir: &TempDir) -> board::Image {
    let cards = board::read(dir.path()).unwrap();
    let mut images = cards.into_iter().filter_map(|card| match card.content {
        board::Content::Image(image) => Some(image),
        _ => None,
    });
    images.next().unwrap()
}

#[gpui_kit::test]
fn the_bar_offers_to_edit_only_one_image(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    assert!(!has_tool("Edit", cx));
    let at = grip(&boards, "Welcome.md", cx);
    cx.simulate_click(at, Modifiers::default());
    assert!(!has_tool("Edit", cx) && has_tool("Color", cx));
    let at = grip(&boards, "Lantern.svg", cx);
    cx.simulate_click(at, Modifiers::default());
    assert!(has_tool("Edit", cx) && !has_tool("Note", cx));
    use_tool("Back", cx);
    assert!(!has_tool("Edit", cx) && has_tool("Note", cx));
    cx.simulate_keystrokes("secondary-a");
    assert!(!has_tool("Edit", cx));
}

#[gpui_kit::test]
fn an_image_is_edited_and_saved_at_once(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
    let (layout, original) = (read("board.json"), read("Lantern.svg"));
    let bounds = |id: &'static str, cx: &mut VisualTestContext| {
        settle(cx);
        cx.update(|window, _| window.find(id).bounds())
    };
    let at = grip(&boards, "Lantern.svg", cx);
    cx.simulate_click(at, Modifiers::default());

    use_tool("Edit", cx);
    press("rotate-left", cx);
    cx.simulate_keystrokes("delete secondary-z left");
    press("edit-cancel", cx);
    assert!(!is_editing(&boards, cx));
    use_tool("Edit", cx);
    press("flip-vertical", cx);
    cx.simulate_keystrokes("escape");
    assert!(!is_editing(&boards, cx));
    use_tool("Edit", cx);
    press("edit-save", cx);
    assert!(is_editing(&boards, cx));
    assert_eq!(read("board.json"), layout);

    press("crop", cx);
    let whole = bounds("edited-image", cx);
    assert_eq!(bounds("crop-selection", cx), whole);
    let half = |length: Pixels| f32::from(length) / 2.;
    let (across, down) = (half(whole.size.width), half(whole.size.height));
    pull("crop-top-left", (across, down), cx);
    press("rotate-left", cx);
    let (image, selection) = (bounds("edited-image", cx), bounds("crop-selection", cx));
    assert!((selection.right() - image.right()).abs() < px(1.));
    assert!((selection.top() - image.top()).abs() < px(1.));
    press("flip-horizontal", cx);
    press("crop", cx);
    assert!(cx.update(|window, _| window.try_find("crop-selection").is_none()));
    assert_eq!(read("board.json"), layout);

    press("edit-save", cx);
    assert!(!is_editing(&boards, cx));
    let edit = lantern(&dir).edit;
    assert_eq!((edit.rotate, edit.flip), (90, true));
    let crop = edit.crop.unwrap();
    for part in [crop.x, crop.y, crop.w, crop.h] {
        assert!((part - 0.5).abs() < 0.001, "{crop:?}");
    }
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert_eq!(read("board.json"), layout);
    cx.simulate_keystrokes("secondary-y");
    settle(cx);
    assert_eq!(lantern(&dir).edit, edit);
    assert_eq!(read("Lantern.svg"), original);
}

#[gpui_kit::test]
fn the_large_image_is_edited_and_shown_again(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    add_photo(&dir, "photo.png", (120, 80), (300, 600), &boards, cx);
    open_lantern(&boards, cx);
    cx.simulate_keystrokes("right");
    let rotate = |name: &str| {
        let cards = board::read(dir.path()).unwrap();
        let card = cards.into_iter().find(|card| card.name == name).unwrap();
        board::Place::of(&card).edit.rotate
    };
    let is_large = |cx: &mut VisualTestContext| {
        settle(cx);
        cx.update(|window, _| window.try_find("large-image").is_some())
    };
    press("edit-shown", cx);
    assert!(is_editing(&boards, cx) && !is_large(cx));
    press("rotate-left", cx);
    press("edit-save", cx);
    assert!(!is_editing(&boards, cx) && is_large(cx));
    assert_eq!((rotate("photo.png"), rotate("Lantern.svg")), (270, 0));

    press("edit-shown", cx);
    cx.simulate_keystrokes("escape");
    assert!(!is_editing(&boards, cx) && is_large(cx));
    cx.simulate_keystrokes("escape");
    assert!(!is_viewing(&boards, cx));
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert_eq!(rotate("photo.png"), 0);
}

#[gpui_kit::test]
fn editing_an_image_ends_when_the_image_is_gone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let at = grip(&boards, "Lantern.svg", cx);
    cx.simulate_click(at, Modifiers::default());
    use_tool("Edit", cx);
    fs::remove_file(dir.path().join("Lantern.svg")).unwrap();
    look(&boards, cx);
    wait(cx);
    settle(cx);
    assert!(boards.read_with(cx, |boards, _| boards.image_editor.is_none()));
}
