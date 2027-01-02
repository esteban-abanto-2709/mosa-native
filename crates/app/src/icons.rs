use std::borrow::Cow;
use std::sync::LazyLock;

use gpui_kit::*;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::theme::{HEADING_FONT, LOGO, LOGO_MARK};

mod names;

pub use names::{choose, pastel};

const PHOSPHOR: &str = include_str!("../assets/phosphor-duotone.tsv");
const FOLDER: &str = "phosphor/";

const DEFAULT: &str = "squares-four";
const LETTERS: &str = "text:";
const MOST_LETTERS: usize = 4;

const ALIASES: [(&str, &[&str]); 6] = [
    ("recipe", &["cooking", "kitchen"]),
    ("travel", &["suitcase", "airplane"]),
    ("trip", &["suitcase", "airplane"]),
    ("novel", &["book"]),
    ("story", &["book"]),
    ("character", &["user"]),
];

struct Drawing {
    name: &'static str,
    shapes: &'static str,
    tags: Vec<&'static str>,
}

static DRAWINGS: LazyLock<Vec<Drawing>> = LazyLock::new(|| {
    let read = |line: &'static str| {
        let mut parts = line.split('\t');
        Some(Drawing {
            name: parts.next()?,
            shapes: parts.next()?,
            tags: parts.next()?.split(',').collect(),
        })
    };
    PHOSPHOR.lines().filter_map(read).collect()
});

gpui_kit::assets::icon_assets!(
    ImageIcons,
    [
        ArrowUpRight,
        Ban,
        BetweenHorizontalEnd,
        BetweenVerticalEnd,
        BringToFront,
        Check,
        ChevronLeft,
        ChevronsUpDown,
        CodeXml,
        Crop,
        Ellipsis,
        File,
        FileArchive,
        FileImage,
        FileMusic,
        FilePlay,
        FileText,
        Heading,
        Image,
        ImageOff,
        ImageUp,
        Import,
        Languages,
        LayoutDashboard,
        Link2,
        LocateFixed,
        Lock,
        LockOpen,
        MessageSquare,
        Minus,
        PanelTop,
        Repeat,
        RotateCcwSquare,
        SendToBack,
        Spline,
        SquareArrowOutUpRight,
        SquareCenterlineDashedHorizontal,
        SquareCenterlineDashedVertical,
        StickyNote,
        TableColumnsSplit,
        TableRowsSplit,
        Tag,
        Trash,
        X,
    ]
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let Some(name) = path.strip_prefix(FOLDER) else {
            return match ImageIcons.load(path)? {
                Some(icon) => Ok(Some(icon)),
                None => gpui_kit::assets::Assets.load(path),
            };
        };
        Ok(find(name).map(|shapes| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">{shapes}</svg>"#
            );
            Cow::Owned(svg.into_bytes())
        }))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

fn find(name: &str) -> Option<&'static str> {
    let place = DRAWINGS.binary_search_by(|icon| icon.name.cmp(name)).ok()?;
    Some(DRAWINGS[place].shapes)
}

fn fold(text: &str) -> String {
    let marks_off = text.nfd().filter(|c| !is_combining_mark(*c));
    marks_off.collect::<String>().to_lowercase()
}

fn forms(word: &str) -> Vec<&str> {
    let mut forms = vec![word];
    for end in ["es", "s"] {
        let form = word.strip_suffix(end).unwrap_or(word);
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms.retain(|form| form.len() > 1);
    forms
}

fn score(icon: &Drawing, term: &str, is_alias: bool, is_typing: bool) -> Option<usize> {
    let mut words = icon.name.split('-');
    if words.clone().any(|word| word == term) {
        return Some(usize::from(is_alias));
    }
    if let Some(place) = icon.tags.iter().position(|tag| *tag == term) {
        return Some(4 + 2 * place + usize::from(is_alias));
    }
    if !is_typing || is_alias {
        None
    } else if words.any(|word| word.starts_with(term)) {
        Some(200)
    } else {
        let is_start = icon.tags.iter().any(|tag| tag.starts_with(term));
        is_start.then_some(400)
    }
}

pub fn search(text: &str, is_typing: bool) -> Vec<&'static str> {
    let text = fold(text);
    let words = text.split(|c: char| !c.is_ascii_alphanumeric());
    let mut terms = Vec::new();
    for form in words.flat_map(forms) {
        terms.push((form, false));
        let aliases = ALIASES.iter().filter(|(word, _)| *word == form);
        terms.extend(aliases.flat_map(|(_, others)| others.iter().map(|other| (*other, true))));
    }
    let best = |icon: &Drawing| {
        let scores = terms
            .iter()
            .filter_map(|(term, is_alias)| score(icon, term, *is_alias, is_typing));
        Some((scores.min()?, icon.name))
    };
    let mut found: Vec<_> = DRAWINGS.iter().filter_map(best).collect();
    found.sort_by_key(|(score, _)| *score);
    found.into_iter().map(|(_, name)| name).collect()
}

pub fn letters_of(name: &str) -> Vec<String> {
    let mut letters = fold(name).to_uppercase();
    letters.retain(|c| c.is_ascii_alphanumeric());
    let sizes = (1..=MOST_LETTERS.min(letters.len())).rev();
    sizes.map(|size| lettered(&letters[..size])).collect()
}

pub fn typed_letters(typed: &str) -> Option<String> {
    let letters = fold(typed.trim()).to_uppercase();
    are_letters(&letters).then(|| lettered(&letters))
}

pub fn all_letters() -> impl Iterator<Item = String> {
    ('A'..='Z')
        .chain('0'..='9')
        .map(|c| lettered(&c.to_string()))
}

pub fn label(icon: &str) -> &str {
    icon.strip_prefix(LETTERS).unwrap_or(icon)
}

fn lettered(letters: &str) -> String {
    format!("{LETTERS}{letters}")
}

fn are_letters(text: &str) -> bool {
    let is_letter = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit();
    (1..=MOST_LETTERS).contains(&text.len()) && text.chars().all(is_letter)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Glyph {
    Image(SharedString),
    Letters(SharedString),
}

pub fn logo(size: f32) -> Div {
    let part = move |length: f32| px(length * size / 32.);
    let square = |x: f32, y: f32, radius: f32, opacity: f32| {
        div()
            .absolute()
            .left(part(x))
            .top(part(y))
            .size(part(7.))
            .rounded(part(radius))
            .bg(LOGO_MARK.opacity(opacity))
    };
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .rounded(part(8.))
        .bg(rgb(LOGO))
        .child(square(8., 8., 2., 1.))
        .child(square(17., 8., 3.5, 0.25))
        .child(square(8., 17., 2., 0.75))
        .child(square(17., 17., 2., 0.5))
}

impl Glyph {
    pub fn new(icon: Option<&str>) -> Self {
        let icon = icon.unwrap_or(DEFAULT);
        if let Some(letters) = icon.strip_prefix(LETTERS)
            && are_letters(letters)
        {
            return Self::Letters(letters.to_string().into());
        }
        let name = if find(icon).is_some() { icon } else { DEFAULT };
        Self::Image(format!("{FOLDER}{name}").into())
    }

    pub fn draw(&self, size: Pixels, color: Hsla) -> AnyElement {
        match self {
            Self::Image(path) => svg()
                .path(path.clone())
                .size(size)
                .text_color(color)
                .into_any_element(),
            Self::Letters(letters) => {
                let share = [200., 150., 124., 100.][letters.len() - 1] / 256.;
                div()
                    .text_size(size * share)
                    .line_height(size)
                    .font_family(HEADING_FONT)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(letters.clone())
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use gpui_kit::AssetSource;

    use super::{Assets, DRAWINGS, Glyph, letters_of, search, typed_letters};

    #[test]
    fn icons_load_by_name() {
        let load = |path: &str| Assets.load(path).ok().flatten();
        let pot = String::from_utf8(load("phosphor/cooking-pot").unwrap().into()).unwrap();
        assert!(pot.starts_with("<svg") && pot.ends_with("</svg>") && pot.contains("opacity"));
        assert!(load("phosphor/acorn").is_some() && load("phosphor/yin-yang").is_some());
        assert!(load("phosphor/nothing").is_none() && load("phosphor/").is_none());
        assert!(load("icons/folder-open.svg").is_some());
    }

    #[test]
    fn every_icon_named_in_the_code_exists() {
        let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut found = 0;
        while let Some(folder) = folders.pop() {
            for path in fs::read_dir(folder).unwrap().map(|it| it.unwrap().path()) {
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|it| it == "rs") {
                    let code = fs::read_to_string(path).unwrap();
                    let texts = code.split('"');
                    for icon in texts.filter(|it| it.starts_with("icons/") && it.ends_with(".svg"))
                    {
                        assert!(Assets.load(icon).ok().flatten().is_some(), "{icon}");
                        found += 1;
                    }
                }
            }
        }
        assert!(found > 10);
    }

    #[test]
    fn icons_are_found_in_the_order_of_mosa() {
        assert_eq!(DRAWINGS.len(), 1512);
        assert!(DRAWINGS.is_sorted_by_key(|icon| icon.name));
        let first = |text, is_typing, count| search(text, is_typing)[..count].to_vec();
        assert_eq!(
            first("car", true, 5),
            [
                "cable-car",
                "car",
                "car-battery",
                "car-profile",
                "car-simple"
            ]
        );
        assert_eq!(search("car", true).len(), 81);
        assert_eq!(
            first("food", true, 3),
            ["bowl-food", "carrot", "fork-knife"]
        );
        assert_eq!(search("guit", true), ["guitar"]);
        assert!(search("guit", false).is_empty() && search("  ", true).is_empty());
        assert_eq!(
            search("Recipes", false),
            ["cooking-pot", "chef-hat", "jar", "jar-label", "oven"]
        );
        assert_eq!(search("M\u{fa}sic", false).len(), 66);
        assert_eq!(first("Travel", false, 1), ["airplane"]);
        assert_eq!(search("Travel", false).len(), 26);
        assert_eq!(
            search("Game Level Design", false),
            ["game-controller", "dribbble-logo"]
        );
    }

    #[test]
    fn letters_come_from_the_name_or_from_what_is_typed() {
        assert_eq!(letters_of("\u{d1}u 2"), ["text:NU2", "text:NU", "text:N"]);
        assert_eq!(letters_of("Recipes").len(), 4);
        assert!(letters_of("\u{65e5}\u{672c}").is_empty());
        assert_eq!(typed_letters(" rec ").as_deref(), Some("text:REC"));
        for typed in ["", "recip", "a b", "\u{65e5}"] {
            assert_eq!(typed_letters(typed), None, "{typed}");
        }
    }

    #[test]
    fn an_unknown_icon_shows_the_default_one() {
        let image = |name: &str| Glyph::Image(format!("phosphor/{name}").into());
        assert_eq!(Glyph::new(Some("cooking-pot")), image("cooking-pot"));
        for icon in [
            None,
            Some(""),
            Some("nothing"),
            Some("text:"),
            Some("text:LARGE"),
            Some("text:ñ"),
        ] {
            assert_eq!(Glyph::new(icon), image("squares-four"), "{icon:?}");
        }
        assert_eq!(Glyph::new(Some("text:REC")), Glyph::Letters("REC".into()));
    }
}
