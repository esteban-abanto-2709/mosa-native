use std::sync::LazyLock;

use board::{Error, Flaw, LAYOUT_FILE, TAGS_FILE, Where, ZipFlaw};
use gpui_kit::SharedString;
use i18n_embed::LanguageLoader;
use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "locales"]
struct Files;

pub static TEXTS: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let texts = fluent_language_loader!();
    texts
        .load_fallback_language(&Files)
        .expect("the English texts are part of the app");
    texts.set_use_isolating(false);
    texts
});

macro_rules! tr {
    ($($message:tt)*) => {
        gpui_kit::SharedString::from(i18n_embed_fl::fl!($crate::i18n::TEXTS, $($message)*))
    };
}
pub(crate) use tr;

pub fn explain(error: &Error) -> String {
    let told = match error {
        Error::Io(error) => return error.to_string(),
        Error::Damaged(flaw) => damaged(LAYOUT_FILE, flaw),
        Error::DamagedTrash(flaw) => tr!("error-damaged-trash", reason = describe(flaw)),
        Error::DamagedTags(flaw) => damaged(TAGS_FILE, flaw),
        Error::Unreadable(boards) => tr!("error-unreadable", boards = list(boards)),
        Error::NoTag(name) => tr!("error-no-tag", tag = name.as_str()),
        Error::TagTaken(name) => tr!("error-tag-taken", tag = name.as_str()),
        Error::Changed => tr!("error-changed"),
        Error::Moved(name) => tr!("error-moved", card = name.as_str()),
        Error::LineMoved => tr!("error-line-moved"),
        Error::ColumnMoved => tr!("error-column-moved"),
        Error::Restacked => tr!("error-restacked"),
        Error::NotText => tr!("error-not-text"),
        Error::BadName => tr!("error-bad-name"),
        Error::Taken => tr!("error-taken"),
        Error::Gone(name) => tr!("error-gone", card = name.as_str()),
        Error::InsideItself => tr!("error-inside-itself"),
        Error::NotCover => tr!("error-not-cover"),
        Error::BadZip(ZipFlaw::Damaged) => tr!("error-zip-damaged"),
        Error::BadZip(ZipFlaw::UnsafeNames) => tr!("error-zip-unsafe"),
        Error::BadZip(ZipFlaw::Foreign) => tr!("error-zip-foreign"),
        Error::BadZip(ZipFlaw::TooBig) => tr!("error-zip-too-big"),
    };
    told.into()
}

fn damaged(file: &str, flaw: &Flaw) -> SharedString {
    tr!("error-damaged", file = file, reason = describe(flaw))
}

fn describe(flaw: &Flaw) -> String {
    let told = match flaw {
        Flaw::NotObject => tr!("error-not-object"),
        Flaw::NotList => tr!("error-not-list"),
        &Flaw::KeyNotList(key) => tr!("error-key-not-list", key = key),
        Flaw::NoTags => tr!("error-no-tag-list"),
        Flaw::Syntax(reason) => return reason.clone(),
    };
    told.into()
}

pub fn locate(place: &Where) -> String {
    match place {
        Where::Home => tr!("board-home").into(),
        Where::Inside(path) => path.clone(),
        Where::InTrash(path) => tr!("error-in-trash", board = path.as_str()).into(),
        Where::Trash => tr!("error-the-trash").into(),
    }
}

pub fn list(places: &[Where]) -> String {
    let places: Vec<_> = places.iter().map(locate).collect();
    places.join(", ")
}
