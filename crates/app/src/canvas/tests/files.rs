use std::prelude::v1::test;

use super::*;

fn open_images<'a>(
    dir: &tempfile::TempDir,
    spots: &[(&str, i64)],
    cx: &'a mut TestAppContext,
) -> (Entity<Canvas>, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(crate::note::editor::init);
    let mut moves = Vec::new();
    for (name, x) in spots {
        let photo = image::RgbImage::new(600, 400);
        photo.save(dir.path().join(name)).unwrap();
        moves.push(Move {
            name: (*name).into(),
            x: *x,
            ..Default::default()
        });
    }
    board::save_moves(dir.path(), &moves).unwrap();
    let folder = dir.path().to_path_buf();
    let cards = board::read(&folder).unwrap();
    let (canvas, cx) = cx.add_window_view(|window, cx| {
        let saver = cx.new(|_| Saver::default());
        let images = cx.new(|_| Images::default());
        Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    settle(cx);
    cx.run_until_parked();
    settle(cx);
    (canvas, cx)
}

fn photo(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    image::RgbImage::new(60, 40).save(&path).unwrap();
    path
}

#[gpui_kit::test]
fn dropped_files_land_under_the_cursor_and_are_undone_together(cx: &mut TestAppContext) {
    let outside = tempfile::tempdir().unwrap();
    let (dir, canvas, cx) = open_file("one", None, cx);
    std::fs::write(outside.path().join("Plan.pdf"), "text").unwrap();
    std::fs::create_dir(outside.path().join("Trip")).unwrap();
    let files = [photo(&outside, "a.png"), outside.path().join("Trip")];
    let files = files.into_iter().chain([outside.path().join("Plan.pdf")]);
    let at = point(px(390.), px(280.));
    cx.simulate_event(FileDropEvent::Entered {
        position: at,
        paths: ExternalPaths(files.collect()),
    });
    cx.simulate_event(FileDropEvent::Pending { position: at });
    cx.simulate_event(FileDropEvent::Submit { position: at });
    cx.run_until_parked();

    assert_eq!(selected(&canvas, cx), ["Plan.pdf", "a.png"]);
    let spots = |canvas: &Canvas| {
        let spot = |name| canvas.cards[canvas.index_of(name).unwrap()].spot;
        (spot("a.png"), spot("Plan.pdf"))
    };
    let (a, b) = (Spot { x: 200.0, y: 200.0 }, Spot { x: 520.0, y: 200.0 });
    assert_eq!(canvas.read_with(cx, |canvas, _| spots(canvas)), (a, b));
    let notice = canvas.read_with(cx, |canvas, _| canvas.notice()).unwrap();
    assert!(notice.ends_with("Left out: Trip"), "{notice}");
    assert_eq!(board::read(dir.path()).unwrap().len(), 3);
    assert!(outside.path().join("a.png").exists());

    keys("secondary-z", cx);
    assert_eq!(board::read(dir.path()).unwrap().len(), 1);
    keys("secondary-y", cx);
    assert_eq!(board::read(dir.path()).unwrap().len(), 3);
    assert_eq!(canvas.read_with(cx, |canvas, _| spots(canvas)), (a, b));
}

#[gpui_kit::test]
fn a_double_click_opens_files_and_links_outside(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(crate::note::editor::init);
    let dir = tempfile::tempdir().unwrap();
    let files = [
        ("Plan.pdf", "text"),
        ("Setup.exe", "text"),
        ("Site.link", "URL=https://example.com/a"),
        ("Trap.link", "URL=file:///C:/Windows/calc.exe"),
    ];
    let mut moves = Vec::new();
    for (index, (name, text)) in files.into_iter().enumerate() {
        std::fs::write(dir.path().join(name), text).unwrap();
        moves.push(Move {
            name: name.into(),
            y: 100 * index as i64,
            ..Default::default()
        });
    }
    board::save_moves(dir.path(), &moves).unwrap();
    let folder = dir.path().to_path_buf();
    let cards = board::read(&folder).unwrap();
    let (canvas, cx) = cx.add_window_view(|window, cx| {
        let saver = cx.new(|_| Saver::default());
        let images = cx.new(|_| Images::default());
        Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    let open = |name: &str, cx: &mut VisualTestContext| {
        let at = canvas.read_with(cx, |canvas, _| canvas.grip(name));
        double_click(at, cx);
        cx.run_until_parked();
    };
    open("Trap.link", cx);
    assert_eq!(cx.opened_url(), None);
    assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_some());
    open("Site.link", cx);
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));

    open("Setup.exe", cx);
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.opened_path(), None);
    open("Plan.pdf", cx);
    assert_eq!(cx.opened_path(), Some(dir.path().join("Plan.pdf")));
    open("Setup.exe", cx);
    assert_eq!(cx.opened_path(), Some(dir.path().join("Plan.pdf")));
    cx.simulate_prompt_answer("Open");
    cx.run_until_parked();
    assert_eq!(cx.opened_path(), Some(dir.path().join("Setup.exe")));
}

#[gpui_kit::test]
fn images_and_files_are_pasted_at_the_cursor(cx: &mut TestAppContext) {
    let outside = tempfile::tempdir().unwrap();
    let (dir, canvas, cx) = open_file("one", None, cx);
    let bytes = |format| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let picture = image::RgbImage::new(60, 40);
        picture.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    };
    let png = gpui_kit::Image::from_bytes(ImageFormat::Png, bytes(image::ImageFormat::Png));
    let bmp = gpui_kit::Image::from_bytes(ImageFormat::Bmp, bytes(image::ImageFormat::Bmp));
    let files = ExternalPaths(vec![photo(&outside, "a.png")].into());
    let copied = [
        ClipboardEntry::Image(png),
        ClipboardEntry::Image(bmp),
        ClipboardEntry::ExternalPaths(files),
    ];
    cx.simulate_click(point(px(600.), px(400.)), Modifiers::default());
    for entry in copied {
        let text = ClipboardString::new("text".into());
        let entries = vec![entry, ClipboardEntry::String(text)];
        cx.write_to_clipboard(ClipboardItem { entries });
        keys("secondary-v", cx);
    }
    let cards = board::read(dir.path()).unwrap();
    let names: Vec<_> = cards.iter().map(|card| card.name.as_str()).collect();
    let pasted = ["Pasted image.png", "Pasted image 2.png", "a.png"];
    assert_eq!(names[..3], pasted);
    for card in &cards[..3] {
        assert!(matches!(card.content, Content::Image(_)));
        assert_eq!(card.position, Some((410.0, 320.0)));
    }
    assert_eq!(selected(&canvas, cx), ["a.png"]);

    let address = "https://example.com/a\n";
    cx.write_to_clipboard(ClipboardItem::new_string(address.into()));
    keys("secondary-v", cx);
    assert_eq!(selected(&canvas, cx), ["example.com.link"]);
    let cards = board::read(dir.path()).unwrap();
    assert_eq!(cards[3].position, Some((410.0, 336.0)));
    keys("secondary-z", cx);
    assert_eq!(board::read(dir.path()).unwrap().len(), 4);
}

#[gpui_kit::test]
fn text_is_pasted_as_a_note_at_the_cursor(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", None, cx);
    let paste = |text: &str, html: Option<&str>, cx: &mut VisualTestContext| {
        crate::note::editor::COPIED.set(html.map(Into::into));
        cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
        keys("secondary-v", cx);
    };
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    cx.simulate_click(point(px(600.), px(400.)), Modifiers::default());
    paste(" \n\t\n", Some("<p><b> </b></p>"), cx);
    assert_eq!(board::read(dir.path()).unwrap().len(), 1);

    paste("two\n\nthree", None, cx);
    assert_eq!(read("Note 2.md"), "two\n\nthree");
    assert_eq!(selected(&canvas, cx), ["Note 2.md"]);
    let cards = board::read(dir.path()).unwrap();
    assert_eq!(cards[0].position, Some((410.0, 330.0)));
    assert_eq!(cards[0].width, Some(300.0));

    let html = "<p>x <b>bold</b></p><ul><li>one</li></ul>";
    paste("x bold\none", Some(html), cx);
    assert_eq!(read("Note 3.md"), "x **bold**\n\n- one");
    assert_eq!(selected(&canvas, cx), ["Note 3.md"]);

    keys("secondary-z", cx);
    assert!(!dir.path().join("Note 3.md").exists());
    assert!(dir.path().join("Note 2.md").exists());
    let trashed = std::fs::read_dir(dir.path().join(".mosa/trash")).unwrap();
    let mut texts =
        trashed.filter_map(|it| std::fs::read_to_string(it.unwrap().path().join("Note 3.md")).ok());
    assert!(texts.any(|text| text == "x **bold**\n\n- one"));
    keys("secondary-shift-z", cx);
    assert_eq!(read("Note 3.md"), "x **bold**\n\n- one");
}

#[gpui_kit::test]
fn an_image_keeps_its_proportions(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (canvas, cx) = open_images(&dir, &[("a.png", 0)], cx);
    let mut drag = |x: f64, y: f64, dx: f32, dy: f32| {
        let from = point(px(x as f32 + 40.), px(y as f32 + 40.));
        cx.update(|window, cx| window.drag(from, from + point(px(dx), px(dy)), cx));
        cx.run_until_parked();
        settle(cx);
        let area = canvas.read_with(cx, |canvas, _| canvas.cards[0].drawn_area());
        assert_eq!(size_on_disk(&dir), (Some(area.w), None));
        (area.w, area.h)
    };
    assert_eq!(drag(300.0, 50.0, 60.0, 0.0), (360.0, 240.0));
    assert_eq!(drag(100.0, 240.0, 0.0, 40.0), (420.0, 280.0));
    assert_eq!(drag(416.0, 276.0, -90.0, -100.0), (330.0, 220.0));
    assert_eq!(drag(330.0, 50.0, -900.0, 0.0).0, MIN_IMAGE_WIDTH);
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    assert_eq!(size_on_disk(&dir), (Some(330.0), None));
}

#[gpui_kit::test]
fn only_the_images_near_the_view_are_loaded(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (canvas, cx) = open_images(&dir, &[("a.png", 0), ("b.jpg", 9000)], cx);
    let ready = |cx: &mut VisualTestContext| {
        canvas.read_with(cx, |canvas, cx| {
            assert_eq!(canvas.cards[0].drawn_height, 200.0);
            let images = canvas.images.read(cx);
            ["a.png", "b.jpg"].map(|name| {
                let picture = images.picture(&dir.path().join(name));
                matches!(picture, Picture::Ready(_))
            })
        })
    };
    assert_eq!(ready(cx), [true, false]);
    canvas.update(cx, |canvas, cx| {
        canvas.view.corner.x = 8900.0;
        cx.notify();
    });
    settle(cx);
    cx.run_until_parked();
    assert_eq!(ready(cx), [true, true]);
}
