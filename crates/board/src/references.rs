use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use regex::{Captures, Regex};

use crate::trash::{Entry, board_dir, is_plain, move_entries, read_entries};
use crate::{Where, is_card, normalized, write_file};

const KEPT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'');

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)```.*?```|`[^`\n]*`|(\]\()(?:<([^>\n]*)>|([^)\s]+))").unwrap()
});
static ABSOLUTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:[a-z][\w+.-]*:|[/\\#?])").unwrap());
static BOARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^Board=([^\r\n]*)").unwrap());
static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^Id=([^\r\n]*)").unwrap());
static ID_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?im)^Id=[^\r\n]*(?:\r?\n)?").unwrap());
static NOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^Note=([^\r\n]*)").unwrap());

pub(crate) struct Holder {
    pub(crate) file: PathBuf,
    pub(crate) at: Vec<String>,
    before: Option<Vec<String>>,
}

pub(crate) struct Copy {
    pub(crate) at: Vec<String>,
    pub(crate) target: Vec<String>,
}

pub(crate) fn find_copies(root: &Path) -> Vec<Copy> {
    let mut holders = Vec::new();
    find_holders(root, Vec::new(), &mut holders, &mut Vec::new());
    holders.retain(|holder| is_synced(&holder.file));
    holders.sort_by(|a, b| a.at.cmp(&b.at));
    let copy = |Holder { file, at, .. }| {
        let target = read_copy(&file).ok()?;
        Some(Copy { at, target })
    };
    holders.into_iter().filter_map(copy).collect()
}

fn is_synced(file: &Path) -> bool {
    let extension = file.extension().unwrap_or_default();
    extension.eq_ignore_ascii_case("synced")
}

pub(crate) fn read_copy(file: &Path) -> io::Result<Vec<String>> {
    let bytes = fs::read(file)?;
    Ok(read_target(&NOTE, &String::from_utf8_lossy(&bytes)))
}

pub(crate) fn read_pointer(file: &Path) -> io::Result<(Vec<String>, Option<String>)> {
    let text = String::from_utf8_lossy(&fs::read(file)?).into_owned();
    let id = ID.captures(&text).map(|found| found[1].trim().to_string());
    Ok((read_target(&BOARD, &text), id.filter(|id| !id.is_empty())))
}

pub(crate) fn write_pointer(file: &Path, target: &[String], id: &str) -> io::Result<()> {
    let Ok(old) = String::from_utf8(fs::read(file)?) else {
        return Ok(());
    };
    let text = ID_LINE.replace_all(&old, "");
    let text = BOARD.replace(&text, |_: &Captures| {
        board_pointer(target, Some(id)).trim_end().to_string()
    });
    if text == old {
        return Ok(());
    }
    write_file(file, text.as_bytes())
}

pub(crate) fn board_pointer(target: &[String], id: Option<&str>) -> String {
    let id = id.map(|id| format!("Id={id}\n")).unwrap_or_default();
    format!("Board={}\n{id}", target.join("/"))
}

pub(crate) fn read_shortcut(file: &Path) -> io::Result<Vec<String>> {
    let bytes = fs::read(file)?;
    Ok(read_target(&BOARD, &String::from_utf8_lossy(&bytes)))
}

pub(crate) fn write_copy(file: &Path, target: &[String]) -> io::Result<()> {
    write_file(file, pointer(target).as_bytes())
}

pub(crate) fn pointer(target: &[String]) -> String {
    format!("Note={}\n", target.join("/"))
}

pub type Trip = (Vec<String>, Vec<String>);

pub(crate) fn follow(root: &Path, trips: &[Trip], everywhere: bool) -> Vec<Where> {
    if trips.iter().all(|(from, to)| from == to) {
        return Vec::new();
    }
    follow_since(root, trips, everywhere, &entries_at(root))
}

pub(crate) fn entries_at(root: &Path) -> HashMap<String, Vec<String>> {
    let entries = read_entries(root).into_iter();
    entries
        .map(|entry| (entry.id.clone(), entry.at()))
        .collect()
}

pub(crate) fn follow_since(
    root: &Path,
    trips: &[Trip],
    everywhere: bool,
    old: &HashMap<String, Vec<String>>,
) -> Vec<Where> {
    let mut left = Vec::new();
    let mut holders = Vec::new();
    find_holders(root, Vec::new(), &mut holders, &mut left);
    for holder in &mut holders {
        holder.before = came_from(&holder.at, trips);
    }
    if everywhere && move_entries(root, |path| arrives(path, trips)).is_err() {
        left.push(Where::Trash);
    }
    let entries = read_entries(root);
    for entry in &entries {
        let at = entry.at();
        let before = old.get(&entry.id).unwrap_or(&at);
        let start = holders.len();
        find_inside(entry.file(root), at.clone(), &mut holders, &mut left);
        for holder in &mut holders[start..] {
            holder.before = (at != *before).then(|| [before, &holder.at[at.len()..]].concat());
        }
    }
    if !everywhere {
        holders.retain(|holder| holder.before.is_some());
    }
    relink(root, holders, &entries, trips, &mut left);
    left
}

pub(crate) fn lead_from(root: &Path, board: &[String], trash: &Path) -> io::Result<()> {
    let (mut holders, mut left) = (Vec::new(), Vec::new());
    for dir in [&board_dir(root, board), trash] {
        find_holders(dir, Vec::new(), &mut holders, &mut left);
    }
    let entries = read_entries(root);
    for Holder { file, .. } in holders {
        correct(&file, |text| {
            let Kind::Pointer(line) = kind(&file)? else {
                return None;
            };
            let target = read_target(line, text);
            let whole = [board, &target].concat();
            let is_lost = !target.is_empty() && !exists(root, &entries, &target);
            (is_lost && exists(root, &[], &whole)).then(|| write_target(line, text, &whole))?
        })?;
    }
    Ok(())
}

pub(crate) fn move_pointers(dir: &Path, to: &[String]) -> io::Result<()> {
    let mut holders = Vec::new();
    find_holders(dir, Vec::new(), &mut holders, &mut Vec::new());
    for Holder { file, .. } in holders {
        correct(&file, |text| {
            let Kind::Pointer(line) = kind(&file)? else {
                return None;
            };
            let text = ID_LINE.replace_all(text, "");
            let target = read_target(line, &text);
            let is_safe = !target.is_empty() && target.iter().all(|name| is_plain(name));
            let whole = is_safe.then(|| [to, &target].concat());
            write_target(line, &text, &whole.unwrap_or_default())
        })?;
    }
    Ok(())
}

pub(crate) fn follow_copy(root: &Path, trip: Trip) -> Vec<Where> {
    let (mut holders, mut left) = (Vec::new(), Vec::new());
    let to = trip.1.clone();
    find_inside(board_dir(root, &to), to, &mut holders, &mut left);
    let trips = [trip];
    for holder in &mut holders {
        holder.before = came_from(&holder.at, &trips);
    }
    relink(root, holders, &read_entries(root), &trips, &mut left);
    left
}

fn relink(
    root: &Path,
    holders: Vec<Holder>,
    entries: &[Entry],
    trips: &[Trip],
    left: &mut Vec<Where>,
) {
    let find = |target: &[String]| {
        let target = arrives(target, trips).unwrap_or_else(|| target.to_vec());
        exists(root, entries, &target).then_some(target)
    };
    for Holder { file, at, before } in holders {
        let before = before.as_ref().unwrap_or(&at);
        let corrected = correct(&file, |text| match kind(&file)? {
            Kind::Note => rebase(text, folder(before), folder(&at), find),
            Kind::Pointer(line) => {
                let target = read_target(line, text);
                arrives(&target, trips)?;
                write_target(line, text, &find(&target)?)
            }
        });
        if corrected.is_err() {
            left.push(Where::Inside(at.join("/")));
        }
    }
}

pub(crate) fn arrives(target: &[String], trips: &[Trip]) -> Option<Vec<String>> {
    let trips = trips
        .iter()
        .filter(|(from, _)| inside(target, from).is_some());
    let (from, to) = trips.max_by_key(|(from, _)| from.len())?;
    swapped(target, from, to)
}

fn came_from(at: &[String], trips: &[Trip]) -> Option<Vec<String>> {
    let trips = trips.iter().filter(|(_, to)| inside(at, to).is_some());
    let (from, to) = trips.max_by_key(|(_, to)| to.len())?;
    swapped(at, to, from)
}

pub(crate) enum Kind {
    Note,
    Pointer(&'static Regex),
}

pub(crate) fn kind(file: &Path) -> Option<Kind> {
    let extension = file.extension()?.to_string_lossy().to_lowercase();
    match extension.as_str() {
        "md" => Some(Kind::Note),
        "shortcut" => Some(Kind::Pointer(&BOARD)),
        "synced" => Some(Kind::Pointer(&NOTE)),
        _ => None,
    }
}

fn correct(file: &Path, change: impl FnOnce(&str) -> Option<String>) -> io::Result<()> {
    if kind(file).is_none() {
        return Ok(());
    }
    let Ok(text) = String::from_utf8(fs::read(file)?) else {
        return Ok(());
    };
    match change(&text) {
        Some(new) if new != text => write_file(file, new.as_bytes()),
        _ => Ok(()),
    }
}

pub(crate) fn find_holders(
    dir: &Path,
    at: Vec<String>,
    found: &mut Vec<Holder>,
    left: &mut Vec<Where>,
) {
    let Ok(files) = fs::read_dir(dir) else {
        left.push(Where::Inside(at.join("/")));
        return;
    };
    for file in files.flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !is_card(&name) {
            continue;
        }
        let mut at = at.clone();
        at.push(normalized(&name));
        let file = file.path();
        if is_folder(&file) {
            find_holders(&file, at, found, left);
        } else if kind(&file).is_some() {
            found.push(Holder {
                file,
                at,
                before: None,
            });
        }
    }
}

fn find_inside(file: PathBuf, at: Vec<String>, found: &mut Vec<Holder>, left: &mut Vec<Where>) {
    if is_folder(&file) {
        find_holders(&file, at, found, left);
    } else {
        found.push(Holder {
            file,
            at,
            before: None,
        });
    }
}

fn is_folder(file: &Path) -> bool {
    fs::symlink_metadata(file).is_ok_and(|file| file.is_dir())
}

fn exists(root: &Path, entries: &[Entry], target: &[String]) -> bool {
    if !target.iter().all(|name| is_plain(name)) {
        return false;
    }
    let mut trashed = entries.iter().filter_map(|entry| entry.find(root, target));
    board_dir(root, target).exists() || trashed.any(|file| file.exists())
}

pub(crate) fn inside<'a>(target: &'a [String], board: &[String]) -> Option<&'a [String]> {
    let (start, inside) = target.split_at_checked(board.len())?;
    let mut names = start.iter().zip(board);
    names
        .all(|(name, board)| normalized(name) == normalized(board))
        .then_some(inside)
}

fn swapped(target: &[String], from: &[String], to: &[String]) -> Option<Vec<String>> {
    Some([to, inside(target, from)?].concat())
}

fn folder(at: &[String]) -> &[String] {
    at.split_last().map_or(&[], |(_, folder)| folder)
}

pub(crate) fn read_target(line: &Regex, text: &str) -> Vec<String> {
    let value = line.captures(text).map_or("", |found| {
        found.get(1).map_or("", |value| value.as_str().trim())
    });
    let names = value.split('/').filter(|name| !name.is_empty());
    names.map(normalized).collect()
}

pub(crate) fn write_target(line: &Regex, text: &str, target: &[String]) -> Option<String> {
    let value = line.captures(text)?.get(1)?;
    let (before, after) = (&text[..value.start()], &text[value.end()..]);
    Some(format!("{before}{}{after}", target.join("/")))
}

fn rebase(
    text: &str,
    from: &[String],
    to: &[String],
    find: impl Fn(&[String]) -> Option<Vec<String>>,
) -> Option<String> {
    let link = |found: &Captures| {
        let whole = || found[0].to_string();
        let Some(href) = found.get(2).or(found.get(3)).map(|href| href.as_str()) else {
            return whole();
        };
        let Some(target) = resolve(from, href).and_then(|target| find(&target)) else {
            return whole();
        };
        if resolve(to, href).as_ref() == Some(&target) {
            return whole();
        }
        let end = href.find(['?', '#']).unwrap_or(href.len());
        format!("{}{}{}", &found[1], board_link(to, &target), &href[end..])
    };
    Some(LINK.replace_all(text, link).into_owned())
}

pub(crate) fn cut_links(text: &str, from: &[String], base: &[String], to: &[String]) -> String {
    let (mut cut, mut done) = (String::new(), 0);
    for found in LINK.captures_iter(text) {
        let all = found.get_match();
        let Some(href) = found.get(2).or(found.get(3)) else {
            continue;
        };
        if all.start() < done || href.is_empty() || ABSOLUTE.is_match(href.as_str()) {
            continue;
        }
        cut.push_str(&text[done..all.start()]);
        done = all.end();
        let target = resolve(from, href.as_str());
        if let Some(target) = target.as_ref().and_then(|target| inside(target, base)) {
            let find = |_: &[String]| Some(target.to_vec());
            cut.push_str(&rebase(all.as_str(), from, to, find).unwrap_or_default());
            continue;
        }
        let line = text[done..].split('\n').next().unwrap_or_default();
        let Some((open, close)) = opening(&cut).zip(line.find(')')) else {
            cut.push_str("](");
            continue;
        };
        cut.remove(open);
        if cut[..open].ends_with('!') {
            cut.remove(open - 1);
        }
        done += close + 1;
    }
    cut.push_str(&text[done..]);
    cut
}

fn opening(text: &str) -> Option<usize> {
    let mut closed = 0;
    text.rmatch_indices(['[', ']']).find_map(|(at, bracket)| {
        match bracket {
            "]" => closed += 1,
            _ if closed == 0 => return Some(at),
            _ => closed -= 1,
        }
        None
    })
}

pub fn linked_board(from: &[String], href: &str) -> Option<Vec<String>> {
    resolve(from, href).filter(|path| path.iter().all(|name| is_plain(name)))
}

fn resolve(from: &[String], href: &str) -> Option<Vec<String>> {
    if href.is_empty() || ABSOLUTE.is_match(href) {
        return None;
    }
    let mut path = from.to_vec();
    for part in href.split(['?', '#']).next()?.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                path.pop()?;
            }
            name => path.push(percent_decode_str(name).decode_utf8().ok()?.into_owned()),
        }
    }
    Some(path)
}

pub fn board_link(from: &[String], to: &[String]) -> String {
    let shared = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let mut parts = vec!["..".to_string(); from.len() - shared];
    if parts.is_empty() {
        parts.push(".".into());
    }
    let names = to[shared..].iter();
    parts.extend(names.map(|name| utf8_percent_encode(name, KEPT).to_string()));
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> Vec<String> {
        text.split_terminator('/').map(String::from).collect()
    }

    #[test]
    fn a_link_never_leads_out_of_the_project() {
        let linked = |href: &str| linked_board(&path("A"), href);
        assert_eq!(linked("../D%20d"), Some(path("D d")));
        assert_eq!(linked(".."), Some(Vec::new()));
        for href in [
            "../..",
            "%2e%2e/%2e%2e",
            "a%2Fb",
            "C%3A",
            "https://a.b",
            "#x",
        ] {
            assert_eq!(linked(href), None, "{href}");
        }
    }

    #[test]
    fn a_link_keeps_its_target_when_the_note_changes_board() {
        let find = |target: &[String]| Some(target.to_vec());
        let moved = |text: &str| rebase(text, &path("A/B"), &path("C"), find).unwrap();
        assert_eq!(
            moved("[x](../D%20d) and [y](<E e>)"),
            "[x](../A/D%20d) and [y](../A/B/E%20e)"
        );
        for same in [
            "[x](https://a.b/c)",
            "[x](#top)",
            "[x](/D)",
            "[x](../../../D)",
            "[x](%ff)",
            "- [ ] (../D)",
            "```\n[x](../D)\n```",
        ] {
            assert_eq!(moved(same), same);
        }
        assert_eq!(moved("`[x](../D)` [x](../D)"), "`[x](../D)` [x](../A/D)");
    }

    #[test]
    fn only_a_link_that_leads_somewhere_else_is_written_again() {
        let find = |target: &[String]| (target[0] == "D").then(|| path("E (1)/Ñ"));
        let text = "[x](../D#a) [y](../G)\r\n";
        let new = rebase(text, &path("A"), &path("A"), find).unwrap();
        assert_eq!(new, "[x](../E%20%281%29/%C3%91#a) [y](../G)\r\n");
        assert_eq!(
            resolve(&path("A"), "../E%20%281%29/%C3%91#a"),
            Some(path("E (1)/Ñ"))
        );
        let same = |target: &[String]| Some(target.to_vec());
        let text = "[x](./D) [y](D/../D)";
        assert_eq!(rebase(text, &path("A"), &path("A"), same).unwrap(), text);
    }

    #[test]
    fn a_link_that_leads_outside_is_left_as_text() {
        let cut = |text: &str| cut_links(text, &path("A/B"), &path("A"), &path("B"));
        for (text, left) in [
            ("a [x](../../D) b", "a x b"),
            ("![x [1]](<../../D d> \"t\") [y](../../../..)", "x [1] y"),
            (
                "[x](../C#a) [y](https://a.b)",
                "[x](../C#a) [y](https://a.b)",
            ),
            ("[x](../../A/C)", "[x](../C)"),
            ("`[x](../../D)` [x](..)", "`[x](../../D)` [x](..)"),
        ] {
            assert_eq!(cut(text), left);
        }
    }

    #[test]
    fn a_pointer_keeps_the_rest_of_its_file() {
        let text = "[x]\r\nboard=/A/B/ \r\nOther=1";
        assert_eq!(read_target(&BOARD, text), path("A/B"));
        let new = write_target(&BOARD, text, &path("C/B")).unwrap();
        assert_eq!(new, "[x]\r\nboard=C/B\r\nOther=1");
        assert!(read_target(&NOTE, text).is_empty());
    }
}
