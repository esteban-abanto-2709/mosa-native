use std::time::{Duration, Instant};

use note::{Block, Char, Document, Edit, Format, Link, List, Look, Pos, compose, reads_the_same};

const RED: u32 = 0xF52929;
const YELLOW: u32 = 0xFFCE26;
const MESSY: &str = "Title\n===\n\n__Bold__ and _it_ &amp; \\*x\\*  \nhard\\\nbreak\n\n* one\n+ two\n    * deep  \n\n3) c\n\n> quote **q**\n> - in\n\n> [!NOTE]\n> hey\n\n```rust\nlet a = 1;\n```\n\n| a|b |\n|--|:-:|\n|1 | **2**|\n\n<div>\nraw\n</div>\n\n---\n[ref]: http://a.b\nsee [x][ref] and ![i](p.png) <u>u</u> www.a.com.\n\n- [ ] t\n  more **a\n  b** end\n";

fn at(source: &str, strip: usize, at: usize) -> Edit {
    let mut edit = Edit::new(source.into());
    edit.move_to(Pos::new(strip, at), false);
    edit
}

fn keys(edit: &mut Edit, text: &str) {
    for char in text.chars() {
        if char == '\n' {
            edit.enter();
        } else {
            edit.insert(&char.to_string());
        }
    }
}

fn typed(source: &str, strip: usize, place: usize, text: &str) -> String {
    let mut edit = at(source, strip, place);
    keys(&mut edit, text);
    edit.document().source().into()
}

fn typed_at_end(source: &str, text: &str) -> String {
    let mut edit = Edit::new(source.into());
    edit.move_to(edit.end(), false);
    keys(&mut edit, text);
    edit.document().source().into()
}

fn select(edit: &mut Edit, from: (usize, usize), to: (usize, usize)) {
    edit.move_to(Pos::new(from.0, from.1), false);
    edit.move_to(Pos::new(to.0, to.1), true);
}

fn after(source: &str, place: (usize, usize), change: impl FnOnce(&mut Edit)) -> String {
    let mut edit = at(source, place.0, place.1);
    change(&mut edit);
    edit.document().source().into()
}

fn after_selecting(
    source: &str,
    from: (usize, usize),
    to: (usize, usize),
    change: impl FnOnce(&mut Edit),
) -> String {
    let mut edit = Edit::new(source.into());
    select(&mut edit, from, to);
    change(&mut edit);
    edit.document().source().into()
}

#[test]
fn typing_markdown_formats_it_when_closed() {
    for text in [
        "**hola** a",
        "*hola* a",
        "~~hola~~ a",
        "`hola` a",
        "-5 grados",
        "1.5 kilos",
        "+1 voto",
        "_hola_ a",
        "#tag",
        "a * b",
        "snake_case_name",
        "[x](http://a.b) c",
    ] {
        for source in ["", "- lista\n\n", "texto\n\n"] {
            assert_eq!(typed_at_end(source, text), format!("{source}{text}"));
        }
    }
    let mut edit = Edit::new(String::new());
    keys(&mut edit, "ñandú **hola** y");
    let strip = &edit.document().strips()[0];
    assert_eq!(strip.text(), "ñandú hola y");
    assert!(strip.chars[7].look.bold);
    assert!(!strip.chars[11].look.bold);
}

#[test]
fn typing_makes_blocks() {
    assert_eq!(typed_at_end("", "# Title\ntext"), "# Title\n\ntext");
    assert_eq!(typed_at_end("", "- a\nb\n\nend"), "- a\n- b\n\nend");
    assert_eq!(typed_at_end("", "1. a\nb"), "1. a\n2. b");
    assert_eq!(typed_at_end("", "- [ ] a\nb"), "- [ ] a\n- [ ] b");
    let nested = after("- a", (0, 1), |edit| {
        edit.enter();
        assert!(edit.indent());
        keys(edit, "b");
    });
    assert_eq!(nested, "- a\n  - b");
    assert_eq!(typed_at_end("", "> a\nb\n\nc"), "> a\n>\n> b\n\nc");
    assert_eq!(typed_at_end("a\n\n", "---b"), "a\n\n---\n\nb");
    assert_eq!(typed_at_end("a\n\n", "```x\ny"), "a\n\n```\nx\ny\n```");
    assert_eq!(typed("a\n\n\n\nb", 1, 0, "```x"), "a\n\n```\nx\n```\n\nb");
    assert_eq!(typed_at_end("a", "\n\n- b"), "a\n\n\n\n- b");
}

#[test]
fn symbols_that_would_break_the_line_above_are_escaped() {
    let source = after("text", (0, 4), |edit| {
        edit.soft_break();
        keys(edit, "== a");
    });
    assert_eq!(Document::new(source).strips()[1].text(), "== a");
}

#[test]
fn enter_splits_paragraphs() {
    assert_eq!(typed("one two", 0, 3, "\n"), "one\n\n two");
    assert_eq!(typed("**one two**", 0, 3, "\n"), "**one**\n\n **two**");
    assert_eq!(typed("a\nb", 0, 1, "\n"), "a\n\nb");
    assert_eq!(typed("a\n\nb", 0, 1, "\nx"), "a\n\nx\n\nb");
    assert_eq!(typed("a\n\nb", 1, 0, "\n"), "a\n\n\n\nb");
    assert_eq!(typed("Title\n===\n\nb", 0, 5, "\nx"), "# Title\n\nx\n\nb");
    assert_eq!(typed("- [x] a", 0, 1, "\nb"), "- [x] a\n- [ ] b");
    assert_eq!(
        typed("- a\n- b\n- c", 1, 1, "\n\nx"),
        "- a\n- b\n\nx\n\n- c"
    );
    assert_eq!(typed("```\na\n```", 0, 1, "\n\n\nx"), "```\na\n```\n\nx");
}

#[test]
fn a_soft_break_stays_in_the_paragraph() {
    let soft = |source: &str, place| {
        after(source, place, |edit| {
            edit.soft_break();
            edit.insert("x");
        })
    };
    assert_eq!(soft("ab", (0, 1)), "a\nxb");
    assert_eq!(soft("ab\n\nc", (0, 2)), "ab\nx\n\nc");
    assert_eq!(soft("- ab", (0, 2)), "- ab\n  x");
    assert_eq!(soft("> ab", (0, 2)), "> ab\n> x");
}

#[test]
fn typing_at_the_end_of_a_format_goes_on() {
    assert_eq!(
        typed("**hello**", 0, 5, " big world"),
        "**hello big world**"
    );
    let mut edit = Edit::new(String::new());
    keys(&mut edit, "a ");
    edit.toggle(Format::Bold);
    keys(&mut edit, "dos tres");
    edit.toggle(Format::Bold);
    keys(&mut edit, " fin");
    assert_eq!(edit.document().source(), "a **dos tres** fin");
    assert_eq!(typed("[x](http://a.b)", 0, 1, "y"), "[x](http://a.b)y");
}

#[test]
fn formats_toggle_and_come_back_exactly() {
    let mut edit = Edit::new("one two three".into());
    select(&mut edit, (0, 4), (0, 7));
    edit.toggle(Format::Bold);
    assert_eq!(edit.document().source(), "one **two** three");
    edit.toggle(Format::Color(RED));
    let both = "one <span style=\"color:#F52929\">**two**</span> three";
    assert_eq!(edit.document().source(), both);
    edit.toggle(Format::Highlight(YELLOW));
    let marked = "one <mark style=\"background:#FFCE26\">**two**</mark> three";
    assert_eq!(edit.document().source(), marked);
    edit.clear_color();
    edit.toggle(Format::Bold);
    assert_eq!(edit.document().source(), "one two three");
    edit.undo();
    assert_eq!(edit.document().source(), "one **two** three");
    edit.redo();
    edit.toggle(Format::Code);
    assert_eq!(edit.document().source(), "one `two` three");
    let code = after_selecting("a `b*c*`", (0, 2), (0, 6), |edit| edit.toggle(Format::Code));
    assert_eq!(Document::new(code).strips()[0].text(), "a b*c*");
}

#[test]
fn formats_inside_formats_stay_in_markdown() {
    let red = |edit: &mut Edit| edit.toggle(Format::Color(RED));
    let inside = |written: &str| format!("<span style=\"color:#{RED:06X}\">{written}</span>");
    let party = inside("party");
    assert_eq!(
        after_selecting("A **small party** in *it*", (0, 8), (0, 13), red),
        format!("A **small {party}** in *it*")
    );
    assert_eq!(
        after_selecting("A **small** party", (0, 2), (0, 13), red),
        format!("A {}", inside("**small** party"))
    );
    let bold = |edit: &mut Edit| edit.toggle(Format::Bold);
    assert_eq!(
        after_selecting("*a b* c", (0, 2), (0, 5), bold),
        "*a* ***b*** **c**"
    );
}

#[test]
fn links() {
    let link = |url: &str| Some(Link::new(url));
    let set = after_selecting("see this", (0, 4), (0, 8), |e| e.set_link(link("../A b")));
    assert_eq!(set, "see [this](../A%20b)");
    assert_eq!(
        after("a ", (0, 2), |e| e.set_link(link("http://x.y"))),
        "a [http://x.y](http://x.y)"
    );
    let source = "a [this](http://a.b) c";
    assert_eq!(
        after(source, (0, 4), |e| e.set_link(link("http://c.d"))),
        "a [this](http://c.d) c"
    );
    assert_eq!(after(source, (0, 4), |e| e.set_link(None)), "a this c");
    let found = at(source, 0, 4).link().map(|link| link.url().to_string());
    assert_eq!(found.as_deref(), Some("http://a.b"));
}

#[test]
fn deleting() {
    let erase = |edit: &mut Edit| edit.delete(true, false);
    assert_eq!(after_selecting("a **bc** d", (0, 2), (0, 4), erase), "a  d");
    assert_eq!(
        after_selecting("one **two\nthree** four\nx", (0, 5), (1, 2), erase),
        "one **tree** four\nx"
    );
    let bold = "**a** b**c**";
    assert_eq!(after_selecting(bold, (0, 0), (0, 4), erase), "");
    let last = "x\n\n**a**";
    assert_eq!(after_selecting(last, (1, 0), (1, 1), erase), "x\n\n");
    assert_eq!(after("a\n\nb", (1, 0), erase), "ab");
    assert_eq!(after("a\n\n\n\nb", (1, 0), erase), "a\n\nb");
    assert_eq!(after("# a", (0, 0), erase), "a");
    assert_eq!(after("- a\n- b\n- c", (1, 0), erase), "- a\n\nb\n\n- c");
    assert_eq!(after("- a\n  - b", (1, 0), erase), "- a\n- b");
    assert_eq!(after("> a\n> b", (0, 0), erase), "a\nb");
    assert_eq!(after("> [!NOTE]\n> a", (0, 0), erase), "a");
    assert_eq!(after("a\n\n---\n\nb", (2, 0), erase), "a\n\nb");
    assert_eq!(after("```\na\n```", (0, 0), erase), "a");
    assert_eq!(
        after_selecting("- a\n- b\n\nc", (0, 0), (2, 1), erase),
        "- "
    );
    assert_eq!(
        after_selecting("a\n\n```\nb\nc\n```\n\nd", (0, 1), (1, 1), erase),
        "a\n\n```\nc\n```\n\nd"
    );
    assert_eq!(
        after_selecting("a\n\n```\nb\nc\n```\n\nd", (2, 0), (3, 1), erase),
        "a\n\n```\nb\n\n```"
    );
    assert_eq!(
        after_selecting("x\n\n|a|b|\n|-|-|\n|c|d|\n\ny", (0, 1), (5, 0), erase),
        "xy"
    );
    assert_eq!(
        after_selecting("|a|b|\n|-|-|\n|c|d|\n\ny", (0, 0), (4, 1), erase),
        ""
    );
    let kept = after_selecting("x\n\n|a|b|\n|-|-|\n|c|d|\n\ny", (0, 0), (2, 1), erase);
    assert_eq!(kept, "\n\n|||\n|-|-|\n|c|d|\n\ny");
}

#[test]
fn lists_change_kind_and_level() {
    let list = |kind| move |edit: &mut Edit| edit.toggle_list(kind);
    assert_eq!(after("a\nb", (1, 0), list(List::Bullet)), "- a\n  b");
    let all = |edit: &mut Edit| {
        edit.select_all();
        edit.toggle_list(List::Bullet);
    };
    assert_eq!(after("a\n\nb\nc\n\nd", (0, 0), all), "- a\n- b\n  c\n- d");
    assert_eq!(after("1. a\n\n2. b", (0, 0), all), "- a\n\n- b");
    assert_eq!(after("- a\n  b", (0, 0), list(List::Bullet)), "a\nb");
    assert_eq!(
        after("- a\n- b\n- c", (1, 0), list(List::Bullet)),
        "- a\n\nb\n\n- c"
    );
    assert_eq!(
        after("- a\n  - b", (0, 0), list(List::Number)),
        "1. a\n   - b"
    );
    assert_eq!(
        after_selecting("a\n\nb\n\nc", (0, 0), (2, 1), list(List::Number)),
        "1. a\n2. b\n3. c"
    );
    assert_eq!(
        after_selecting("- a\n- b", (0, 0), (1, 1), list(List::Task)),
        "- [ ] a\n- [ ] b"
    );
    assert_eq!(after("- [x] a", (0, 0), list(List::Task)), "a");
    assert_eq!(after("> a", (0, 0), list(List::Bullet)), "> - a");
    assert_eq!(
        after("- a\n- b\n  c", (1, 0), |e| assert!(e.indent())),
        "- a\n  - b\n    c"
    );
    assert_eq!(
        after("1. a\n2. b", (1, 0), |e| assert!(e.indent())),
        "1. a\n   1. b"
    );
    assert_eq!(
        after("1. a\n   - b", (1, 0), |e| assert!(e.outdent())),
        "1. a\n2. b"
    );
    assert_eq!(after("- a", (0, 0), |e| assert!(e.indent())), "- a");
}

#[test]
fn nested_lists_keep_their_indentation() {
    const SPACES: &str = "- a\n    - b\n    - c\n        - d";
    const TABS: &str = "- a\n\t- b\n\t- c\n\t\t- d";
    const QUOTE: &str = "> - a\n>     - b\n>     - c\n>         - d";
    let split = |source: &str| typed(source, 1, 1, "\nx");
    assert_eq!(split(SPACES), "- a\n    - b\n    - x\n    - c\n        - d");
    assert_eq!(split(TABS), "- a\n\t- b\n\t- x\n\t- c\n\t\t- d");
    assert_eq!(
        split(QUOTE),
        "> - a\n>     - b\n>     - x\n>     - c\n>         - d"
    );
    assert_eq!(typed("1. a\n\t1. b", 1, 1, "\nx"), "1. a\n\t1. b\n\t2. x");
    assert_eq!(
        typed("- a\n\t- [x] b", 1, 1, "\nx"),
        "- a\n\t- [x] b\n\t- [ ] x"
    );
    assert_eq!(typed("- a\n\t- b", 1, 1, "\n\nx"), "- a\n\t- b\n- x");
    assert_eq!(typed(TABS, 1, 1, "!"), TABS.replace('b', "b!"));

    let indent = |source: &str, strip| after(source, (strip, 0), |edit| assert!(edit.indent()));
    let outdent = |source: &str, strip| after(source, (strip, 0), |edit| assert!(edit.outdent()));
    assert_eq!(indent(SPACES, 2), "- a\n    - b\n      - c\n          - d");
    assert_eq!(indent(TABS, 2), "- a\n\t- b\n\t  - c\n\t\t  - d");
    assert_eq!(outdent(&indent(TABS, 2), 2), TABS);
    assert_eq!(outdent(TABS, 2), "- a\n\t- b\n- c\n\t- d");
    assert_eq!(outdent(SPACES, 2), "- a\n    - b\n- c\n    - d");
    assert_eq!(outdent(QUOTE, 2), "> - a\n>     - b\n> - c\n>     - d");

    let number = |source: &str| after(source, (2, 0), |edit| edit.toggle_list(List::Number));
    assert_eq!(number(TABS), "- a\n\t- b\n\t1. c\n\t\t - d");
    assert_eq!(number(SPACES), "- a\n    - b\n    1. c\n         - d");

    let soft = |source: &str| {
        after(source, (1, 1), |edit| {
            edit.soft_break();
            edit.insert("x");
        })
    };
    assert_eq!(soft("- a\n    - b"), "- a\n    - b\n      x");
    assert_eq!(soft("- a\n\t- b"), "- a\n\t- b\n\t  x");
    assert_eq!(
        after("- a\n\t- b", (1, 1), |edit| edit.insert("\n1\n\n2\n")),
        "- a\n\t- b1\n\n\t  2"
    );
}

#[test]
fn blocks_change() {
    let set = |block| move |edit: &mut Edit| edit.set_block(block);
    assert_eq!(after("a\nb", (0, 0), set(Block::Heading(1))), "# a\nb");
    assert_eq!(after("# a", (0, 0), set(Block::Heading(2))), "## a");
    assert_eq!(after("T\n---\n\nb", (0, 0), set(Block::Normal)), "T\n\nb");
    assert_eq!(after("- a", (0, 0), set(Block::Heading(1))), "# a");
    assert_eq!(
        after("a\nb\n\nc", (0, 0), set(Block::Quote)),
        "> a\n> b\n\nc"
    );
    assert_eq!(
        after("> a\n> b", (0, 0), set(Block::Callout)),
        "> [!NOTE]\n> a\n> b"
    );
    assert_eq!(
        after("> [!NOTE]\n> a\n>\n> b", (0, 0), set(Block::Normal)),
        "a\n\nb"
    );
    assert_eq!(after("", (0, 0), set(Block::Callout)), "> [!NOTE]\n> ");
    assert_eq!(
        after("a **b**\nc", (0, 0), set(Block::Code)),
        "```\na b\n```\nc"
    );
    assert_eq!(
        after("```js\na\nb\n```", (0, 0), set(Block::Normal)),
        "a\nb"
    );
    assert_eq!(
        after("a\n\nb", (0, 0), |e| e.insert_rule()),
        "a\n\n---\n\nb"
    );
    assert_eq!(after("", (0, 0), |e| e.insert_rule()), "---\n\n");
}

#[test]
fn code_keeps_what_is_typed() {
    assert_eq!(
        typed("```\n\n```", 0, 0, "**a** | - # x"),
        "```\n**a** | - # x\n```"
    );
    let source = typed("```\na\n```\n\nb", 0, 1, "\n```c");
    let strips = Document::new(source);
    let texts: Vec<String> = strips.strips().iter().map(|strip| strip.text()).collect();
    assert_eq!(texts, ["a", "```c", "b"]);
}

#[test]
fn a_task_changes_one_byte() {
    assert_eq!(
        after("* [ ] a\n* [X] b\n", (0, 0), |e| e.check(0)),
        "* [x] a\n* [X] b\n"
    );
    assert_eq!(
        after("* [ ] a\n* [X] b\n", (0, 0), |e| e.check(1)),
        "* [ ] a\n* [ ] b\n"
    );
}

#[test]
fn tables() {
    let mut edit = at("intro", 0, 5);
    edit.insert_table();
    for text in ["Name", "Qty", "a|b", "Cake", "2 kg", "x"] {
        keys(&mut edit, text);
        edit.next_cell();
    }
    keys(&mut edit, "Tea");
    assert_eq!(
        edit.document().source(),
        "intro\n\n| Name | Qty | a\\|b |\n| --- | --- | --- |\n| Cake | 2 kg | x |\n| Tea |  |  |"
    );
    let source = "| a | b |\n| --- | --- |\n| c | d |";
    assert_eq!(
        after(source, (0, 0), |e| e.add_column()),
        "| a |  | b |\n| --- | --- | --- |\n| c |  | d |"
    );
    assert_eq!(
        after(source, (1, 0), |e| e.add_row()),
        "| a | b |\n| --- | --- |\n|  |  |\n| c | d |"
    );
    assert_eq!(
        after(source, (3, 0), |e| e.delete_row()),
        "| a | b |\n| --- | --- |"
    );
    assert_eq!(
        after(source, (0, 0), |e| e.delete_row()),
        "| c | d |\n| --- | --- |"
    );
    assert_eq!(
        after(source, (1, 0), |e| e.delete_column()),
        "| a |\n| --- |\n| c |"
    );
    assert_eq!(
        after("a|b\n-|-\nc|d", (1, 0), |e| e.delete_column()),
        "a\n-\nc"
    );
    assert_eq!(after("| a |\n| --- |", (0, 0), |e| e.delete_column()), "");
    assert_eq!(after("| a |\n| --- |", (0, 0), |e| e.delete_row()), "");
    assert_eq!(typed(source, 3, 1, "\nx"), format!("{source}\n| x |  |"));
    let table = "| a      | b |\n| --- | --- |\n|  | **c** |\n";
    assert_eq!(
        typed(table, 0, 1, " dos tres"),
        table.replacen("| a  ", "| a dos tres  ", 1)
    );
    assert_eq!(typed(table, 3, 1, " d"), table.replace('c', "c d"));
}

#[test]
fn a_block_at_the_end_can_be_left() {
    let leave = |source: &str| {
        let mut edit = Edit::new(source.into());
        edit.move_to(edit.end(), false);
        let left = edit.leave_end();
        edit.insert("x");
        (left, edit.document().source().to_string())
    };
    assert_eq!(leave("a"), (false, "ax".into()));
    assert_eq!(leave("```\na\n```"), (true, "```\na\n```\n\nx".into()));
    assert_eq!(leave("|a|\n|-|"), (true, "|a|\n|-|\n\nx".into()));
    assert_eq!(leave("> a"), (true, "> a\n\nx".into()));
}

#[test]
fn several_lines_are_inserted_as_markdown() {
    let paste = |source: &str, place, text: &str| after(source, place, |e| e.insert(text));
    assert_eq!(paste("ab", (0, 1), "x\r\n\r\ny"), "ax\n\nyb");
    assert_eq!(paste("ab", (0, 1), "# x\ny"), "a\n\n# x\nyb");
    assert_eq!(paste("ab", (0, 1), "- x\n- y"), "a\n\n- x\n- y\n\nb");
    assert_eq!(paste("- ", (0, 0), "- x\n- y"), "- x\n- y");
    assert_eq!(paste("> a", (0, 1), "x\n\ny"), "> ax\n>\n> y");
    assert_eq!(paste("```\na\n```", (0, 1), "x\ny"), "```\nax\ny\n```");
    assert_eq!(paste("|a|\n|-|", (0, 1), "x\ny|"), "|ax y\\||\n|-|");
    assert_eq!(paste("a\n\nb", (0, 1), "\n```\nx"), "a\n\n```\nx\n```\n\nb");
}

#[test]
fn copying_gives_markdown() {
    let copy = |source: &str, from, to| {
        let mut edit = Edit::new(source.into());
        select(&mut edit, from, to);
        edit.copy()
    };
    assert_eq!(copy("a **bc** d", (0, 3), (0, 4)), "**c**");
    assert_eq!(copy("- a\n- **b**\n- c", (0, 0), (1, 1)), "- a\n- **b**");
    assert_eq!(copy("|a|b|\n|-|-|\n|c|d|", (0, 0), (3, 1)), "a\tb\nc\td");
    assert_eq!(copy("```\na\nb\n```", (0, 0), (1, 1)), "a\nb");
}

#[test]
fn typing_a_letter_touches_only_that_place() {
    let start = Document::new(MESSY.into());
    let mut changed = Vec::new();
    for (index, strip) in start.strips().iter().enumerate() {
        for place in 0..=strip.chars.len() {
            let source = typed(MESSY, index, place, "z");
            let is_same = |(a, b): &(u8, u8)| a == b;
            let head = MESSY
                .bytes()
                .zip(source.bytes())
                .take_while(is_same)
                .count();
            let tail = MESSY.bytes().rev().zip(source.bytes().rev());
            let tail = tail.take_while(is_same).count();
            if source.len() != MESSY.len() + 1 || head + tail < MESSY.len() {
                changed.push(format!("{} at {place}", strip.text()));
            }
        }
    }
    assert_eq!(changed, ["Bold and it & *x*   at 9", " at 0"]);
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    fn look(&mut self) -> Look {
        let mut look = Look {
            bold: self.roll(3) == 0,
            italic: self.roll(3) == 0,
            strike: self.roll(5) == 0,
            ..Look::default()
        };
        match self.roll(8) {
            0 => look.color = Some(RED),
            1 => look.highlight = Some(YELLOW),
            2 => look.link = Some(Link::new("https://a.com")),
            _ => {}
        }
        look
    }

    fn line(&mut self) -> Vec<Char> {
        let letters: Vec<char> = "abcñé dos. (x), ¿y? *_~`[]<&".chars().collect();
        let mut chars = vec![Char::new('w', self.look())];
        for _ in 0..1 + self.roll(5) {
            let look = self.look();
            for _ in 0..1 + self.roll(5) {
                chars.push(Char::new(letters[self.roll(letters.len())], look.clone()));
            }
        }
        chars
    }
}

#[test]
fn any_mix_of_formats_reads_back_the_same() {
    let mut dice = Dice(7);
    for _ in 0..5000 {
        let chars = dice.line();
        let written = compose(&chars);
        let document = Document::new(written.clone());
        assert_eq!(document.strips().len(), 1, "{written}");
        assert!(
            reads_the_same(&document.strips()[0].chars, &chars),
            "{written}"
        );
    }
}

#[test]
fn random_editing_never_breaks() {
    let words = [
        "a", " ", "*", "**", "`", "|", "- ", "# ", "[", "](u)", "ñ", "🎉", "_", "~~", "<", "1. ",
        "> ", "---", "x\ny", "- a\n- b", "```\nq", "\t- ",
    ];
    let source = format!("{MESSY}\n- a\n\t- [ ] b\n\t\t1. c\n    * d\n\n>\t- e\n>     - f\n");
    for seed in 1..150 {
        let mut dice = Dice(seed * 7919);
        let mut edit = Edit::new(source.clone());
        for _ in 0..60 {
            let mut place = || {
                let strip = dice.roll(edit.document().strips().len());
                Pos::new(strip, dice.roll(edit.end_of(strip).at + 1))
            };
            let (from, to) = (place(), place());
            edit.move_to(from, false);
            if dice.roll(3) == 0 {
                edit.move_to(to, true);
            }
            match dice.roll(30) {
                0 => edit.enter(),
                1 => edit.soft_break(),
                2 => edit.delete(true, false),
                3 => edit.delete(false, true),
                4 => edit.toggle(Format::Bold),
                5 => edit.toggle(Format::Italic),
                6 => edit.toggle(Format::Highlight(YELLOW)),
                7 => edit.toggle(Format::Code),
                8 => edit.toggle_list(List::Task),
                9 => edit.toggle_list(List::Number),
                10 => edit.set_block(Block::Heading(1)),
                11 => edit.set_block(Block::Normal),
                12 => edit.set_block(Block::Code),
                13 => edit.set_block(Block::Callout),
                14 => edit.set_block(Block::Quote),
                15 => edit.insert_rule(),
                16 => edit.insert_table(),
                17 => edit.add_row(),
                18 => edit.add_column(),
                19 => edit.delete_row(),
                20 => edit.delete_column(),
                21 => edit.undo(),
                22 => edit.next_cell(),
                23 => drop(edit.indent()),
                24 => drop(edit.outdent()),
                25 => drop(edit.leave_end()),
                26 => drop(edit.copy()),
                _ => edit.insert(words[dice.roll(words.len())]),
            }
            for pos in [edit.anchor(), edit.head()] {
                assert!(pos.at <= edit.end_of(pos.strip).at);
            }
        }
    }
}

#[test]
fn typing_is_fast_in_a_long_note() {
    let mut edit = Edit::new(format!("{MESSY}\n\n").repeat(40));
    edit.move_to(Pos::new(edit.document().strips().len() / 2, 0), false);
    let start = Instant::now();
    for _ in 0..10 {
        edit.insert("z");
    }
    assert!(start.elapsed() / 10 < Duration::from_millis(100));
}
