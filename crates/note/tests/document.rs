use note::{Document, Kind, Marker};

fn shown(source: &str) -> Vec<String> {
    let document = Document::new(source.into());
    let strips = document.strips().iter().map(|strip| {
        let marker = match strip.marker {
            Some(Marker::Bullet) => "• ".into(),
            Some(Marker::Number(number)) => format!("{number}. "),
            Some(Marker::Task(done)) => format!("({done}) "),
            None => String::new(),
        };
        let kind = match (strip.kind, &strip.quote) {
            (Kind::Code, _) => "code:".into(),
            (Kind::Rule, _) => "rule".into(),
            (Kind::Raw, _) => "raw:".into(),
            (Kind::Cell(at), _) => format!("{},{}:", at.row, at.col),
            (_, Some(quote)) if quote.is_callout => "callout:".into(),
            (_, Some(_)) => "quote:".into(),
            _ => "#".repeat(strip.heading.into()),
        };
        let space = " ".repeat(strip.depth);
        format!("{kind}{space}{marker}{}", strip.text())
    });
    strips.collect()
}

#[test]
fn hides_symbols() {
    assert_eq!(
        shown(
            "# Piñata\na **bo*l*d** ~~no~~ [go](http://a.b) \\*x\\*\nmore\n\nend 🎉 **é** &amp; &lt;"
        ),
        ["#Piñata", "a bold no go *x*", "more", "end 🎉 é & <"]
    );
}

#[test]
fn shows_lists() {
    assert_eq!(
        shown("- a\n  more\n- **b**\n  - c\n\n3. x\n4. y\n\n- [ ] to do\n- [x] done\n- "),
        [
            " • a",
            " more",
            " • b",
            "  • c",
            " 3. x",
            " 4. y",
            " (false) to do",
            " (true) done",
            " • "
        ]
    );
    assert_eq!(
        shown("- [ ] \n- [ ]\n  - a"),
        [" (false) ", " (false) ", "  • a"]
    );
    assert_eq!(shown("-"), ["-"]);
    assert_eq!(shown("- a\n  - \n- b"), [" • a", "  • ", " • b"]);
    assert_eq!(shown("- a\n\n- \nmore"), [" • a", " • ", "more"]);
    assert_eq!(shown("text\n- \n1. "), ["text", " • ", " 1. "]);
    assert_eq!(shown("text\n-"), ["text", "-"]);
}

#[test]
fn hides_the_marker_with_any_indentation() {
    for (lead, deep) in [
        ("  ", "    "),
        ("    ", "        "),
        ("\t", "\t\t"),
        ("  \t", "\t  "),
        ("   ", "\t   "),
    ] {
        for top in ["-", "1."] {
            if top == "1." && lead == "  " {
                continue;
            }
            for quote in ["", "> "] {
                let quote = if lead.contains('\t') { "" } else { quote };
                let source = [
                    format!("{top} One"),
                    format!("{lead}- Two"),
                    format!("{deep}- Three"),
                    format!("{lead}* Four"),
                    format!("{lead}1. Five"),
                    format!("{lead}- [ ] Six"),
                    format!("{lead}- [x]\tSeven"),
                    format!("{lead}-\tEight"),
                    format!("{lead}- "),
                ];
                let source = source.map(|line| format!("{quote}{line}")).join("\n");
                let top = if top == "-" { "•" } else { top };
                let kind = if quote.is_empty() { "" } else { "quote:" };
                let wanted = [
                    format!(" {top} One"),
                    "  • Two".into(),
                    "   • Three".into(),
                    "  • Four".into(),
                    "  1. Five".into(),
                    "  (false) Six".into(),
                    "  (true) Seven".into(),
                    "  • Eight".into(),
                    "  • ".into(),
                ];
                assert_eq!(
                    shown(&source),
                    wanted.map(|line| format!("{kind}{line}")),
                    "{source:?}"
                );
            }
        }
    }
    assert_eq!(shown("  - a\n  - b"), [" • a", " • b"]);
    assert_eq!(shown("-\ta\n\n\tmore"), [" • a", " more"]);
    assert_eq!(
        shown("- a\n\n\t- b\n\n\t  more"),
        [" • a", "  • b", "  more"]
    );
    assert_eq!(shown("-\t- a"), ["  • a"]);
    assert_eq!(
        shown(">\t- a\n>\t\t- b\n> \t- c"),
        ["quote: • a", "quote:  • b", "quote: • c"]
    );
    assert_eq!(shown("- a\r\n\t- b\r\n"), [" • a\r", "  • b\r"]);
}

#[test]
fn shows_blocks() {
    assert_eq!(
        shown(
            "Title\n===\n\n> one **two**\n>\n> - three\n\n> [!NOTE]\n> four\n\n```js\na **b**\n\nc\n```\n\n---\nend"
        ),
        [
            "#Title",
            "quote:one two",
            "quote: • three",
            "callout:four",
            "code:a **b**",
            "code:",
            "code:c",
            "rule",
            "end"
        ]
    );
}

#[test]
fn shows_tables() {
    assert_eq!(
        shown("| a | b\\|c |\n|---|:-:|\n| **c** |  |\n|d|e|\n\nend"),
        ["0,0:a", "0,1:b|c", "1,0:c", "1,1:", "2,0:d", "2,1:e", "end"]
    );
    assert_eq!(shown("> |a|b|\n> |-|-|\n> |c|d|").len(), 4);
}

#[test]
fn shows_empty_paragraphs_as_mosa_does() {
    assert_eq!(shown(""), [""]);
    assert_eq!(shown("a\n"), ["a"]);
    assert_eq!(shown("a\n\n"), ["a", ""]);
    assert_eq!(shown("a\n\nb"), ["a", "b"]);
    assert_eq!(shown("a\n\n\nb"), ["a", "b"]);
    assert_eq!(shown("a\n\n\n\nb"), ["a", "", "b"]);
    assert_eq!(shown("\n\na"), ["", "a"]);
    assert_eq!(shown("> "), ["quote:"]);
    assert_eq!(shown("> a\n>\n> "), ["quote:a", "quote:"]);
    assert_eq!(shown("> [!NOTE]\n> "), ["callout:"]);
}

#[test]
fn keeps_what_it_does_not_understand() {
    let source = "<div>\nraw\n</div>\n\n![i](p.png) <u>u</u>\n\n[ref]: http://a.b";
    let text: Vec<String> = Document::new(source.into())
        .strips()
        .iter()
        .map(|strip| strip.text())
        .collect();
    assert_eq!(
        text,
        [
            "<div>",
            "raw",
            "</div>",
            "![i](p.png) <u>u</u>",
            "[ref]: http://a.b"
        ]
    );
}

#[test]
fn reads_colors_and_links() {
    let source = "<span style=\"color:#F52929\">red</span> <mark style=\"background: #ffce26;\">m</mark> [x](../A%20b) https://a.com/b_c, www.a.com.";
    let document = Document::new(source.into());
    let chars = &document.strips()[0].chars;
    assert_eq!(chars[0].look.color, Some(0xF52929));
    assert_eq!(chars[4].look.highlight, Some(0xFFCE26));
    let url = |at: usize| chars[at].look.link.as_ref().map(|link| link.url());
    assert_eq!(url(6), Some("../A%20b"));
    assert_eq!(url(8), Some("https://a.com/b_c"));
    assert_eq!(url(25), None);
    assert_eq!(url(27), Some("http://www.a.com"));
}

#[test]
fn never_panics_while_typing() {
    let text = "# ñ\n- [ ] **á** _é_ [x](y) 🎉\n1. ~~z~~\n\t- \\* `a` <b>\n===\n| a |\n|--|\n> - q\n> ```\n> x\n```\n<mark style=\"background:#123456\">&amp;";
    for (end, _) in text.char_indices() {
        for (start, _) in text[..end].char_indices() {
            assert!(
                !shown(&text[start..end]).is_empty(),
                "{:?}",
                &text[start..end]
            );
        }
    }
}

#[test]
fn escaped_symbols_keep_their_format() {
    let document = Document::new(r"**a \< \] c** \*".into());
    let strip = &document.strips()[0];
    assert_eq!(strip.text(), "a < ] c *");
    assert!(strip.chars[..7].iter().all(|char| char.look.bold));
    assert!(!strip.chars[8].look.bold);
}

#[test]
fn counts_the_words_that_are_read() {
    for (source, words) in [
        ("", 0),
        ("\n\n---\n", 0),
        ("# Scene 1\n\nA **dark** room.  \nRain", 6),
        ("- [x] Buy milk\n- [ ] \n2. Call *her*", 4),
        ("- One\n    - Two\n\t1. Three\n    - [ ] Four", 4),
        ("> [!NOTE]\n> Keep it\n\n> A quote", 4),
        ("See [the board](../Story%20Board) & go", 5),
        ("| Phase | Cost |\n| --- | :-: |\n| One | 8 |", 4),
        ("```\nlet a\n```", 2),
        ("A <mark style=\"background:#FFCE26\">big **dog**</mark>", 3),
        ("2020 – 2021 well-known", 4),
    ] {
        assert_eq!(Document::new(source.into()).words(), words, "{source}");
    }
}
