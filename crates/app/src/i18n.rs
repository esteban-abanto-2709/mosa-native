mod errors;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::{fs, io};

use gpui_kit::component;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;
use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed::unic_langid::LanguageIdentifier;
use i18n_embed::{DesktopLanguageRequester, I18nAssets, I18nEmbedError, LanguageLoader};
use rust_embed::RustEmbed;
use serde_json::{Value, json};

pub use self::errors::{explain, list, locate};

const NAME: &str = "language-name = ";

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

pub static LANGUAGES: LazyLock<Vec<Language>> = LazyLock::new(|| {
    let found = TEXTS.available_languages(&Files).unwrap_or_default();
    let mut languages: Vec<_> = found.into_iter().map(Language::new).collect();
    languages.sort_by_key(|language| language.name.to_lowercase());
    languages
});

macro_rules! tr {
    ($($message:tt)*) => {
        gpui_kit::SharedString::from(i18n_embed_fl::fl!($crate::i18n::TEXTS, $($message)*))
    };
}
pub(crate) use tr;

pub struct Language {
    id: LanguageIdentifier,
    pub name: SharedString,
}

impl Language {
    fn new(id: LanguageIdentifier) -> Self {
        let file = Files::get(&format!("{id}/{}", TEXTS.language_file_name()));
        let text = file.map(|file| String::from_utf8_lossy(&file.data).into_owned());
        let name = { text.iter() }
            .flat_map(|text| text.lines())
            .find_map(|line| line.strip_prefix(NAME))
            .map_or_else(|| id.to_string(), |name| name.trim().to_string());
        let name = name.into();
        Self { id, name }
    }

    pub fn is_current(&self) -> bool {
        TEXTS.current_language() == self.id
    }
}

pub struct Chosen {
    file: Option<PathBuf>,
}

impl Global for Chosen {}

pub fn default_file() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("mosa-native/language.json"))
}

fn read(file: &Path) -> Option<LanguageIdentifier> {
    let saved: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    saved["language"].as_str()?.parse().ok()
}

fn save(file: &Path, id: &LanguageIdentifier) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(&json!({ "language": id.to_string() }))?;
    board::write_file(file, &bytes)
}

fn pick(
    saved: Option<LanguageIdentifier>,
    system: &[LanguageIdentifier],
    known: &[LanguageIdentifier],
) -> Option<LanguageIdentifier> {
    let saved = saved.filter(|id| known.contains(id));
    saved.or_else(|| {
        let same =
            |id: &&LanguageIdentifier, wanted: &LanguageIdentifier| id.language == wanted.language;
        system.iter().find_map(|wanted| {
            let exact = known.iter().find(|id| *id == wanted);
            let close = known.iter().find(|id| same(id, wanted));
            exact.or(close).cloned()
        })
    })
}

pub fn init(file: Option<PathBuf>, cx: &mut App) {
    let saved = file.as_deref().and_then(read);
    let system = DesktopLanguageRequester::requested_languages();
    let known: Vec<_> = LANGUAGES.iter().map(|it| it.id.clone()).collect();
    cx.set_global(Chosen { file });
    if let Some(id) = pick(saved, &system, &known) {
        speak(&id);
    }
}

fn load(
    texts: &FluentLanguageLoader,
    files: &dyn I18nAssets,
    id: &LanguageIdentifier,
) -> Result<(), I18nEmbedError> {
    let loaded = texts.load_languages(files, std::slice::from_ref(id));
    texts.set_use_isolating(false);
    loaded
}

fn speak(id: &LanguageIdentifier) {
    if let Err(error) = load(&TEXTS, &Files, id) {
        eprintln!("The texts in {id} could not be loaded: {error}");
    }
    component::set_locale(&id.to_string());
}

fn choose(language: &Language, cx: &mut App) {
    speak(&language.id);
    let file = cx.try_global::<Chosen>().and_then(|it| it.file.clone());
    if let Some(file) = &file
        && let Err(error) = save(file, &language.id)
    {
        eprintln!("The language could not be saved: {error}");
    }
    cx.set_global(Chosen { file });
    cx.refresh_windows();
}

pub fn field(
    hint: fn() -> SharedString,
    window: &mut Window,
    cx: &mut Context<InputState>,
) -> InputState {
    cx.observe_global_in::<Chosen>(window, move |field, window, cx| {
        field.set_placeholder(hint(), window, cx);
    })
    .detach();
    InputState::new(window, cx).placeholder(hint())
}

pub fn has_choice() -> bool {
    LANGUAGES.len() > 1
}

pub fn draw_choice(
    button: Button,
    icon: bool,
    anchor: Anchor,
    cx: &App,
) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let current = LANGUAGES.iter().find(|language| language.is_current());
    let name = current
        .map(|language| language.name.clone())
        .unwrap_or_default();
    let label = tr!("language-current", language = name.as_ref());
    button
        .accessibility_label(label)
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .when(icon, |it| {
                    it.child(
                        Icon::empty()
                            .path("icons/languages.svg")
                            .size(px(14.))
                            .text_color(muted),
                    )
                })
                .child(div().flex_1().child(name))
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(px(14.))
                        .text_color(muted),
                ),
        )
        .dropdown_menu_with_anchor(anchor, move |menu, _, _| {
            let menu = if icon { menu } else { menu.min_w(px(222.)) };
            LANGUAGES
                .iter()
                .fold(menu.scrollable(true), |menu, language| {
                    menu.item(
                        PopupMenuItem::new(language.name.clone())
                            .checked(language.is_current())
                            .on_click(move |_, _, cx| choose(language, cx)),
                    )
                })
        })
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::collections::{BTreeMap, BTreeSet};
    use std::prelude::v1::test;

    use fluent_syntax::ast::Entry;
    use fluent_syntax::parser;
    use fluent_syntax::serializer::serialize;
    use i18n_embed_fl::fl;

    use super::*;

    type Messages = BTreeMap<String, BTreeSet<String>>;

    struct Partial;

    impl I18nAssets for Partial {
        fn get_files(&self, path: &str) -> Vec<Cow<'_, [u8]>> {
            match path.strip_prefix("eo/") {
                Some(_) => vec![Cow::Borrowed(b"view = Vido\ntool-note =\n")],
                None => Files.get_files(path),
            }
        }

        fn filenames_iter(&self) -> Box<dyn Iterator<Item = String> + '_> {
            Files.filenames_iter()
        }
    }

    fn messages(path: &str) -> Messages {
        let file = Files::get(path).unwrap();
        let text = String::from_utf8(file.data.into_owned()).unwrap();
        let text = text.replace("\r\n", "\n");
        let resource = parser::parse(text.as_str()).unwrap_or_else(|(_, errors)| {
            let error = &errors[0];
            let line = text[..error.pos.start].lines().count().max(1);
            panic!("{path}, near line {line}: {}", error.kind)
        });
        let mut found = Messages::new();
        for entry in resource.body {
            let Entry::Message(message) = &entry else {
                continue;
            };
            let id = message.id.name.to_string();
            let written = serialize(&fluent_syntax::ast::Resource { body: vec![entry] });
            let names = written.split('$').skip(1).map(|rest| {
                let is_part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
                rest.chars().take_while(|c| is_part(*c)).collect()
            });
            let names = names.collect();
            assert!(
                found.insert(id.clone(), names).is_none(),
                "{path}: {id} is twice"
            );
        }
        found
    }

    #[test]
    fn every_translation_is_well_written() {
        let english = messages("en/mosa_native.ftl");
        for path in Files::iter() {
            let (folder, file) = path.split_once('/').unwrap();
            assert!(
                folder.parse::<LanguageIdentifier>().is_ok(),
                "{folder} is not a language"
            );
            assert_eq!(file, TEXTS.language_file_name(), "{path}");
            let translated = messages(&path);
            assert!(
                translated.contains_key("language-name"),
                "{path}: add language-name"
            );
            for (id, names) in &translated {
                let Some(known) = english.get(id) else {
                    panic!("{path}: {id} is not in the English file");
                };
                let extra: Vec<_> = names.difference(known).collect();
                assert!(extra.is_empty(), "{path}: {id} does not have {extra:?}");
            }
            let missing: Vec<_> = english
                .keys()
                .filter(|id| !translated.contains_key(*id))
                .collect();
            println!("{path}: {} texts to translate {missing:#?}", missing.len());
        }
    }

    #[test]
    fn what_is_not_translated_is_in_english() {
        let texts = fluent_language_loader!();
        load(&texts, &Partial, &"eo".parse().unwrap()).unwrap();
        assert_eq!(fl!(texts, "view"), "Vido");
        assert_eq!(fl!(texts, "tool-note"), "Note");
        let current = fl!(texts, "language-current", language = "Esperanto");
        assert_eq!(current, "Language: Esperanto");
        load(&texts, &Partial, &"en".parse().unwrap()).unwrap();
        assert_eq!(fl!(texts, "view"), "View");
    }

    fn ids(names: &[&str]) -> Vec<LanguageIdentifier> {
        names.iter().map(|name| name.parse().unwrap()).collect()
    }

    #[test]
    fn the_first_language_is_the_one_of_the_system() {
        let known = ids(&["en", "es", "pt-BR"]);
        let picked = |saved: Option<&str>, system: &[&str]| {
            let saved = saved.map(|name| name.parse().unwrap());
            pick(saved, &ids(system), &known).map(|id| id.to_string())
        };
        assert_eq!(picked(None, &["es-PE", "en-US"]).unwrap(), "es");
        assert_eq!(picked(None, &["fr-FR", "pt-BR"]).unwrap(), "pt-BR");
        assert_eq!(picked(None, &["en-US", "es-PE"]).unwrap(), "en");
        assert_eq!(picked(None, &["fr-FR"]), None);
        assert_eq!(picked(Some("en"), &["es-PE"]).unwrap(), "en");
        assert_eq!(picked(Some("fr"), &["es-PE"]).unwrap(), "es");
    }

    #[test]
    fn the_chosen_language_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data/language.json");
        assert_eq!(read(&file), None);
        let id = "pt-BR".parse().unwrap();
        save(&file, &id).unwrap();
        assert_eq!(read(&file), Some(id));
        fs::write(&file, "{").unwrap();
        assert_eq!(read(&file), None);
    }
}
