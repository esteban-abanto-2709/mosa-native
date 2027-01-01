use std::process::{Command, Output};

fn mosa(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mosa"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn a_picture_tells_how_many_cards_are_unsorted() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("Trip");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("One.md"), "One").unwrap();
    let image = folder.path().join("board.png");
    let args = [
        "picture",
        project.to_str().unwrap(),
        image.to_str().unwrap(),
    ];
    let output = mosa(&args);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("1 card is in Unsorted"), "{error}");
    assert!(!image.exists() && !project.join("board.json").exists());

    std::fs::write(project.join("Two.md"), "Two").unwrap();
    std::fs::write(project.join("Three.md"), "Three").unwrap();
    let layout = r#"{ "cards": [{ "name": "One.md", "x": 0, "y": 0 }] }"#;
    std::fs::write(project.join("board.json"), layout).unwrap();
    let output = mosa(&args);
    let message = String::from_utf8(output.stdout).unwrap();
    assert!(message.contains("2 cards are in Unsorted"), "{message}");
    assert!(message.contains("(364 x"), "{message}");
    let picture = image::open(&image).unwrap().into_rgba8();
    let empty = *picture.get_pixel(0, 0);
    let mut margin = picture.rows().take(20).flatten();
    assert!(margin.all(|pixel| *pixel == empty));
}

#[test]
fn an_error_reaches_the_terminal() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("Año 1");
    let project = project.to_str().unwrap();
    for (args, message) in [
        (&["picture", project, "a.png"][..], "Año 1"),
        (&[], "Usage: mosa picture"),
        (&["other"], "Usage: mosa picture"),
    ] {
        let output = mosa(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(message), "{error}");
    }
}

#[test]
fn help_is_successful_and_writes_only_to_stdout() {
    for args in [&["--help"][..], &["picture", "--help"]] {
        let output = mosa(args);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert!(output.stdout.starts_with(b"Usage: mosa picture"));
    }
}

#[test]
fn version_matches_the_app_package() {
    let output = mosa(&["--version"]);
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        concat!("mosa ", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn a_picture_of_a_board_finds_its_project() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("Trip");
    std::fs::create_dir_all(project.join("Menu")).unwrap();
    std::fs::create_dir(project.join("Cast")).unwrap();
    std::fs::create_dir(project.join(".mosa")).unwrap();
    std::fs::write(project.join("Cast/Ana.md"), "Ana\n\nAna\n\nAna").unwrap();
    std::fs::write(project.join("Menu/Ana.synced"), "Note=Cast/Ana.md").unwrap();
    let layout = r#"{ "cards": [{ "name": "Ana.synced", "x": 0, "y": 0 }] }"#;
    std::fs::write(project.join("Menu/board.json"), layout).unwrap();
    let take = |project: &std::path::Path, board: &str, image: &std::path::Path| {
        let (project, image) = (project.to_str().unwrap(), image.to_str().unwrap());
        mosa(&["picture", project, image, "--board", board])
    };
    let images = ["whole.png", "board.png"].map(|name| folder.path().join(name));
    assert!(take(&project, "Menu", &images[0]).status.success());
    assert!(take(&project.join("Menu"), "", &images[1]).status.success());
    let [whole, board] = images.map(|image| image::open(image).unwrap().into_rgba8());
    assert!(whole == board);
    let inside = take(&project.join("Menu"), "", &project.join("Cast/a.png"));
    assert_eq!(inside.status.code(), Some(1));
    let names = |dir: &std::path::Path| std::fs::read_dir(dir).unwrap().count();
    assert_eq!((names(&project), names(&project.join(".mosa"))), (3, 0));
}
