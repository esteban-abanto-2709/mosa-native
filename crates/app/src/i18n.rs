use std::sync::LazyLock;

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
