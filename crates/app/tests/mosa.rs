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
