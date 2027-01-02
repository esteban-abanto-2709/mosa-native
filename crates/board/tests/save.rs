use std::fs;
use std::path::Path;

use board::{Error, Height, Move, Place, Shift, read, save_moves, shift};
use tempfile::TempDir;

fn example_copy() -> TempDir {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Garden Party");
    let copy = tempfile::tempdir().unwrap();
    for file in fs::read_dir(example).unwrap() {
        let file = file.unwrap();
        if file.path().is_file() {
            fs::copy(file.path(), copy.path().join(file.file_name())).unwrap();
        }
    }
    fs::create_dir(copy.path().join("Menu")).unwrap();
    copy
}

fn layout(dir: &TempDir) -> String {
    fs::read_to_string(dir.path().join("board.json")).unwrap()
}

fn move_to(name: &str, x: i64, y: i64) -> Move {
    Move {
        name: name.into(),
        x,
        y,
        ..Default::default()
    }
}

#[test]
fn changes_only_the_size_that_was_given() {
    let dir = example_copy();
    let before = layout(&dir);
    let cafe = "\"x\": 80,\n      \"y\": 300,\n      \"w\": 300,\n      \"h\": 200\n";
    let pinata = "\"x\": 840,\n      \"y\": 100\n";
    let expect = |cafe_after: &str, pinata_after: &str| {
        assert!(before.contains(cafe) && before.contains(pinata));
        let expected = before.replace(cafe, cafe_after);
        assert_eq!(layout(&dir), expected.replace(pinata, pinata_after));
    };

    let narrow = Move {
        width: Some(180),
        ..move_to("Café corner.md", 80, 300)
    };
    let tall = Move {
        height: Some(Height::Fixed(90)),
        ..move_to("Piñata.md", 840, 100)
    };
    save_moves(dir.path(), &[narrow, tall]).unwrap();
    let tall_after = pinata.replace("100\n", "100,\n      \"h\": 90\n");
    expect(&cafe.replace("\"w\": 300", "\"w\": 180"), &tall_after);

    let auto = |name: &str, x, y| Move {
        height: Some(Height::Auto),
        ..move_to(name, x, y)
    };
    let moves = [auto("Café corner.md", 80, 300), auto("Piñata.md", 840, 100)];
    save_moves(dir.path(), &moves).unwrap();
    let auto_after = cafe
        .replace("\"w\": 300", "\"w\": 180")
        .replace(",\n      \"h\": 200", "");
    expect(&auto_after, pinata);
}

#[test]
fn changes_only_the_position_of_the_moved_card() {
    let dir = example_copy();
    let before = layout(&dir);

    save_moves(dir.path(), &[move_to("Piñata.md", -15, 733)]).unwrap();

    let expected = before.replace(
        "\"x\": 840,\n      \"y\": 100",
        "\"x\": -15,\n      \"y\": 733",
    );
    assert_ne!(before, expected);
    assert_eq!(layout(&dir), expected);
}

#[test]
fn keeps_what_someone_else_wrote_after_reading() {
    let dir = example_copy();
    read(dir.path()).unwrap();
    let edited = layout(&dir).replace("\"x\": 80,\n      \"y\": 60", "\"x\": 7,\n      \"y\": 8");
    fs::write(dir.path().join("board.json"), &edited).unwrap();

    save_moves(dir.path(), &[move_to("Piñata.md", 1, 2)]).unwrap();

    let cards = read(dir.path()).unwrap();
    assert_eq!(cards[0].position, Some((7.0, 8.0)));
    assert_eq!(cards[2].position, Some((1.0, 2.0)));
}

#[test]
fn adds_cards_that_had_no_position() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Año nuevo.md"), "").unwrap();

    save_moves(
        dir.path(),
        &[move_to("Año nuevo.md", 3, 4), move_to("Gone.md", 5, 6)],
    )
    .unwrap();

    let cards = read(dir.path()).unwrap();
    assert_eq!(cards[0].position, Some((3.0, 4.0)));
    assert!(!layout(&dir).contains("Gone.md"));
}

#[test]
fn never_overwrites_a_damaged_layout() {
    let dir = example_copy();
    let damaged = &layout(&dir)[..200];
    fs::write(dir.path().join("board.json"), damaged).unwrap();

    let result = save_moves(dir.path(), &[move_to("Welcome.md", 1, 2)]);

    assert!(matches!(result, Err(Error::Damaged(_))));
    assert_eq!(layout(&dir), damaged);
}

#[test]
fn leaves_no_temporary_files() {
    let dir = example_copy();
    let count = || fs::read_dir(dir.path()).unwrap().count();
    let before = count();

    save_moves(dir.path(), &[move_to("Welcome.md", 1, 2)]).unwrap();

    assert_eq!(count(), before);
}

fn back(shift: &Shift) -> Shift {
    Shift {
        name: shift.name.clone(),
        from: shift.to.clone(),
        to: shift.from.clone(),
    }
}

#[test]
fn a_shift_goes_and_comes_back() {
    let dir = example_copy();
    fs::write(dir.path().join("Loose.md"), "").unwrap();
    let before = layout(&dir);
    let shifts = [
        Shift {
            name: "Welcome.md".into(),
            from: Place {
                position: Some((80.0, 60.0)),
                width: Some(340.0),
                color: Some(0xffe08a),
                ..Default::default()
            },
            to: Place {
                position: Some((-5.0, 60.5)),
                width: Some(200.0),
                height: Some(90.0),
                color: Some(0xffe08a),
                ..Default::default()
            },
        },
        Shift {
            name: "Loose.md".into(),
            from: Place::default(),
            to: Place {
                position: Some((1.0, 2.0)),
                ..Default::default()
            },
        },
    ];
    shift(dir.path(), &shifts).unwrap();
    let cards = read(dir.path()).unwrap();
    for shift in &shifts {
        let card = cards.iter().find(|card| card.name == shift.name).unwrap();
        assert_eq!(Place::of(card), shift.to);
    }
    shift(dir.path(), &shifts.each_ref().map(back)).unwrap();
    assert_eq!(layout(&dir), before);
}

#[test]
fn a_shift_writes_nothing_if_a_card_was_changed() {
    let dir = example_copy();
    let step = |name: &str, from: (f64, f64)| Shift {
        name: name.into(),
        from: Place {
            position: Some(from),
            ..Default::default()
        },
        to: Place {
            position: Some((0.0, 0.0)),
            ..Default::default()
        },
    };
    let steps = [
        step("Welcome.md", (80.0, 60.0)),
        step("Piñata.md", (840.0, 100.0)),
    ];
    save_moves(dir.path(), &[move_to("Piñata.md", 840, 101)]).unwrap();
    let theirs = layout(&dir);
    let error = shift(dir.path(), &steps).unwrap_err();
    assert!(matches!(&error, Error::Moved(name) if name == "Piñata.md"));
    assert_eq!(layout(&dir), theirs);

    fs::remove_file(dir.path().join("Piñata.md")).unwrap();
    assert!(shift(dir.path(), &steps[1..]).is_err());

    let wide = Move {
        width: Some(500),
        ..move_to("Welcome.md", 80, 60)
    };
    save_moves(dir.path(), &[wide]).unwrap();
    shift(dir.path(), &steps[..1]).unwrap();
    let card = &read(dir.path()).unwrap()[0];
    assert_eq!((card.position, card.width), (Some((0.0, 0.0)), Some(500.0)));
}

#[test]
fn a_card_with_half_a_position_can_be_placed() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("A.md"), "").unwrap();
    let half = r#"{ "cards": [{ "name": "A.md", "x": 5 }] }"#;
    fs::write(dir.path().join("board.json"), half).unwrap();
    let from = Place::of(&read(dir.path()).unwrap()[0]);
    assert_eq!(from.position, None);
    let to = Place {
        position: Some((30.0, 40.0)),
        ..from.clone()
    };
    let name = "A.md".into();
    shift(dir.path(), &[Shift { name, from, to }]).unwrap();
    assert_eq!(read(dir.path()).unwrap()[0].position, Some((30.0, 40.0)));
}
