use std::fs;
use std::path::Path;

use board::{
    Content, File, Link, Place, Shift, copy_file, create_link, fill_link, read, shift, web_address,
};

fn content(dir: &Path, name: &str) -> Content {
    let cards = read(dir).unwrap();
    let card = cards.into_iter().find(|card| card.name == name);
    card.unwrap().content
}

#[test]
fn a_link_is_read_like_a_windows_shortcut() {
    let dir = tempfile::tempdir().unwrap();
    let link = |text: &str| {
        fs::write(dir.path().join("Site.LINK"), text).unwrap();
        match content(dir.path(), "Site.LINK") {
            Content::Link(link) => link,
            other => panic!("{other:?}"),
        }
    };
    let whole = link(
        "\u{feff}[InternetShortcut]\r\nurl=https://www.example.com/a?b=c\r\nTitle= A = B \r\nImage=https://example.com/i.png\r\nDescription=Año\r\n",
    );
    assert_eq!(whole.site().as_deref(), Some("example.com"));
    let expected = Link {
        url: Some("https://www.example.com/a?b=c".into()),
        title: Some("A = B".into()),
        image: Some("https://example.com/i.png".into()),
        description: Some("Año".into()),
    };
    assert_eq!(whole, expected);
    let unsafe_link = link("URL=file:///C:/Windows/calc.exe\nTitle=Hi\nImage=C:\\a.png\n");
    assert_eq!((unsafe_link.url, unsafe_link.image), (None, None));
    assert_eq!(link(""), Link::default());
}

#[test]
fn a_link_is_filled_without_touching_what_it_has() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Site.link");
    let mine = b"[InternetShortcut]\r\nURL=https://a.com/\r\nTitle=Mine\r\nIconIndex=0\r\n\xff";
    fs::write(&path, mine).unwrap();
    let found = Link {
        title: Some("Other".into()),
        image: Some("https://a.com/i.png".into()),
        description: Some("  One\r\nURL=https://b.com\n two ".into()),
        ..Link::default()
    };
    let refused = fill_link(&path, "https://b.com/", &found);
    assert!(refused.is_err() && fs::read(&path).unwrap() == mine);

    let filled = fill_link(&path, "https://a.com/", &found).unwrap();
    assert_eq!(content(dir.path(), "Site.link"), Content::Link(filled));
    let written = fs::read(&path).unwrap();
    let expected = b"[InternetShortcut]\r\nURL=https://a.com/\r\nImage=https://a.com/i.png\r\nDescription=One URL=https://b.com two\r\nTitle=Mine\r\nIconIndex=0\r\n\xff";
    assert_eq!(written, expected);
    fill_link(&path, "https://a.com/", &found).unwrap();
    assert_eq!(fs::read(&path).unwrap(), expected);

    fs::write(&path, "url=https://a.com/").unwrap();
    let filled = fill_link(&path, "https://a.com/", &found).unwrap();
    assert_eq!(content(dir.path(), "Site.link"), Content::Link(filled));
}

#[test]
fn only_web_addresses_count() {
    for bad in [
        "example.com",
        "file:///C:/a.exe",
        "javascript:alert(1)",
        "ms-settings:",
        "C:\\a.exe",
        "https://",
        "https://a.com and more",
        "",
    ] {
        assert_eq!(web_address(bad), None, "{bad}");
    }
    let good = web_address(" HTTPS://Example.com/Año\n");
    assert_eq!(good.as_deref(), Some("https://example.com/A%C3%B1o"));
}

#[test]
fn any_other_file_has_its_size_and_only_audio_loops() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["Plan.pdf", "Song.MP3"] {
        fs::write(dir.path().join(name), "12345").unwrap();
    }
    fs::write(dir.path().join("Broken.png"), "123").unwrap();
    let layout = r#"{ "cards": [
        { "name": "Plan.pdf", "loop": true, "tags": ["x"] },
        { "name": "Song.MP3", "x": 1, "y": 2, "loop": true }
    ] }"#;
    fs::write(dir.path().join("board.json"), layout).unwrap();
    let file = |size, loops| Content::File(File { size, loops });
    assert_eq!(content(dir.path(), "Plan.pdf"), file(5, false));
    assert_eq!(content(dir.path(), "Song.MP3"), file(5, true));
    assert_eq!(content(dir.path(), "Broken.png"), file(3, false));

    let cards = read(dir.path()).unwrap();
    let from = Place::of(cards.iter().find(|card| card.name == "Song.MP3").unwrap());
    let to = Place {
        loops: false,
        ..from.clone()
    };
    let change = |from: &Place, to: &Place| Shift {
        name: "Song.MP3".into(),
        from: from.clone(),
        to: to.clone(),
    };
    shift(dir.path(), &[change(&from, &to)]).unwrap();
    assert_eq!(content(dir.path(), "Song.MP3"), file(5, false));
    assert!(shift(dir.path(), &[change(&from, &to)]).is_err());
    shift(dir.path(), &[change(&to, &from)]).unwrap();
    assert_eq!(content(dir.path(), "Song.MP3"), file(5, true));
    let written = fs::read_to_string(dir.path().join("board.json")).unwrap();
    assert_eq!(written.matches("\"loop\": true").count(), 2);
}

#[test]
fn a_new_link_is_named_after_its_site() {
    let dir = tempfile::tempdir().unwrap();
    let mut names = Vec::new();
    for url in [
        "https://www.example.com/a",
        "https://example.com/b?c=1&d=%20",
        "http://[::1]:80/",
    ] {
        let card = create_link(dir.path(), url, 3, 4).unwrap();
        assert_eq!(content(dir.path(), &card.name), card.content);
        let Content::Link(link) = card.content else {
            panic!("not a link");
        };
        assert_eq!(link.url, web_address(url));
        names.push(card.name);
    }
    assert_eq!(
        names,
        ["example.com.link", "example.com 2.link", "Link.link"]
    );
}

#[test]
fn any_file_is_copied_with_a_name_that_makes_a_card() {
    let (dir, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let copy = |name: &str, text: &str| {
        let from = outside.path().join(name);
        fs::write(&from, text).unwrap();
        let card = copy_file(dir.path(), &[], &from, 1, 2).unwrap();
        assert!(from.exists());
        assert_eq!(content(dir.path(), &card.name), card.content);
        (card.name, card.content)
    };
    assert_eq!(copy("LICENSE", "a").0, "LICENSE");
    assert_eq!(copy("LICENSE", "a").0, "LICENSE 2");
    assert_eq!(copy("Trip v1.tar.gz", "a").0, "Trip v1.tar.gz");
    assert_eq!(copy(".env", "a").0, "env");
    assert_eq!(copy("board.json", "mine").0, "board 2.json");
    assert_eq!(copy("claude.md", "mine").0, "claude 2.md");
    let (name, link) = copy("Site.URL", "[InternetShortcut]\r\nURL=https://a.com/\r\n");
    assert_eq!(name, "Site.link");
    assert!(matches!(link, Content::Link(link) if link.url.is_some()));
    assert_eq!(read(dir.path()).unwrap().len(), 7);
}
