use std::fs;
use std::path::Path;

use board::{Content, Image, Place, Shift, copy_file, read, save_image, shift};
use image::{DynamicImage, ImageFormat};

fn write(dir: &Path, name: &str, format: ImageFormat) {
    let picture = DynamicImage::new_rgb8(60, 40);
    picture.save_with_format(dir.join(name), format).unwrap();
}

fn image(dir: &Path, name: &str) -> Option<Image> {
    let cards = read(dir).unwrap();
    let card = cards.into_iter().find(|card| card.name == name).unwrap();
    match card.content {
        Content::Image(image) => Some(image),
        Content::File(_) => None,
        content => panic!("{content:?}"),
    }
}

#[test]
fn every_format_is_an_image_with_its_size() {
    let dir = tempfile::tempdir().unwrap();
    for (name, format) in [
        ("a.png", ImageFormat::Png),
        ("b.JPG", ImageFormat::Jpeg),
        ("c.jpeg", ImageFormat::Jpeg),
        ("d.gif", ImageFormat::Gif),
        ("e.webp", ImageFormat::WebP),
        ("really a png.jpg", ImageFormat::Png),
    ] {
        write(dir.path(), name, format);
        let image = image(dir.path(), name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((image.width, image.height), (60.0, 40.0), "{name}");
        assert_eq!((image.title, image.is_vector), (None, false));
    }
}

#[test]
fn a_photo_taken_sideways_has_its_real_size() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "photo.jpg", ImageFormat::Jpeg);
    let path = dir.path().join("photo.jpg");
    let plain = fs::read(&path).unwrap();
    let exif =
        b"\xff\xe1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    let filler = [&b"\xff\xe2\xff\xff"[..], &[0; 0xfffd]].concat();
    let turned = [&plain[..2], exif, &filler.repeat(5), &plain[2..]].concat();
    fs::write(&path, turned).unwrap();
    let image = image(dir.path(), "photo.jpg").unwrap();
    assert_eq!((image.width, image.height), (40.0, 60.0));
}

#[test]
fn what_cannot_be_read_is_another_file() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["text.png", "empty.jpg", "broken.svg", "video.mp4"] {
        let text = if name.starts_with("empty") {
            ""
        } else {
            "<not"
        };
        fs::write(dir.path().join(name), text).unwrap();
        assert_eq!(image(dir.path(), name), None, "{name}");
    }
    fs::create_dir(dir.path().join("Board.png")).unwrap();
    let cards = read(dir.path()).unwrap();
    assert!(
        cards
            .iter()
            .any(|card| matches!(card.content, Content::Board(_)))
    );
}

#[test]
fn a_copied_image_keeps_its_name_and_replaces_nothing() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write(from.path(), "Día 1.photo.PNG", ImageFormat::Png);
    let original = from.path().join("Día 1.photo.PNG");
    fs::write(to.path().join("día 1.photo.png"), "mine").unwrap();
    let layout = r#"{ "cards": [], "tags": ["kept"] }"#;
    fs::write(to.path().join("board.json"), layout).unwrap();

    let first = copy_file(to.path(), &[], &original, 5, -7).unwrap();
    let second = copy_file(to.path(), &[], &original, 325, -7).unwrap();
    assert_eq!(first.name, "Día 1.photo 2.PNG");
    assert_eq!(second.name, "Día 1.photo 3.PNG");
    assert_eq!(
        fs::read(to.path().join("día 1.photo.png")).unwrap(),
        b"mine"
    );
    let bytes = fs::read(&original).unwrap();
    assert_eq!(fs::read(to.path().join(&first.name)).unwrap(), bytes);
    let cards = read(to.path()).unwrap();
    assert_eq!(cards[..2], [first, second]);
    assert_eq!(cards[0].position, Some((5.0, -7.0)));
    assert!(matches!(cards[0].content, Content::Image(_)));

    let pasted = save_image(to.path(), "Pasted image.png", &bytes, 0, 0).unwrap();
    assert_eq!(pasted.name, "Pasted image.png");
    let layout = fs::read_to_string(to.path().join("board.json")).unwrap();
    assert!(layout.contains("kept"));
    assert_eq!(fs::read_dir(to.path()).unwrap().count(), 5);
}

#[test]
fn an_image_that_cannot_be_copied_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    assert!(copy_file(dir.path(), &[], &dir.path().join("gone.png"), 0, 0).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

    fs::write(dir.path().join("board.json"), "damaged").unwrap();
    assert!(save_image(dir.path(), "a.png", b"", 0, 0).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_caption_is_written_changed_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.png", ImageFormat::Png);
    let layout = |title: &str| {
        let text = format!(r#"{{ "cards": [{{ "name": "a.png", "tags": ["kept"]{title} }}] }}"#);
        fs::write(dir.path().join("board.json"), text).unwrap();
    };
    let title = || image(dir.path(), "a.png").unwrap().title;
    let caption = |from: Option<&str>, to: Option<&str>| {
        let place = |title: Option<&str>| Place {
            title: title.map(String::from),
            ..Place::default()
        };
        let (from, to) = (place(from), place(to));
        let name = "a.png".into();
        shift(dir.path(), &[Shift { name, from, to }])
    };

    layout("");
    caption(None, Some("One\nand two")).unwrap();
    assert_eq!(title().as_deref(), Some("One\nand two"));
    assert!(caption(Some("Another"), Some("Mine")).is_err());
    assert_eq!(title().as_deref(), Some("One\nand two"));
    caption(Some("One\nand two"), None).unwrap();
    assert_eq!(title(), None);
    let written = fs::read_to_string(dir.path().join("board.json")).unwrap();
    assert!(written.contains("kept") && !written.contains("title"));

    layout(r#", "title": "  Spaces  ""#);
    caption(Some("Spaces"), Some("None")).unwrap();
    assert_eq!(title().as_deref(), Some("None"));
}
