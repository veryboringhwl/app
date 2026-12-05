use std::sync::LazyLock;

// used i18n_embed as thats what cosmic de does
use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed::{DefaultLocalizer, LanguageLoader, Localizer};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../../i18n"]
struct Localizations;

pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader: FluentLanguageLoader = fluent_language_loader!();

    loader.load_fallback_language(&Localizations).expect("Error while loading fallback language");

    loader
});

#[macro_export]
macro_rules! fl {
    ($message_id:literal $(, $key:ident = $value:expr)* $(,)?) => {{
        $crate::i18n_embed_fl::fl!($crate::locale::LANGUAGE_LOADER, $message_id $(, $key = $value)*)
    }};
}

fn localizer() -> Box<dyn Localizer> {
    Box::from(DefaultLocalizer::new(&*LANGUAGE_LOADER, &Localizations))
}

pub fn localize() {
    let localizer = localizer();
    let requested_languages = i18n_embed::DesktopLanguageRequester::requested_languages();

    if let Err(error) = localizer.select(&requested_languages) {
        eprintln!("Error while loading language for Spicetify {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
    use i18n_embed::{DefaultLocalizer, LanguageLoader, Localizer};

    use super::Localizations;

    fn keys(source: &str) -> BTreeSet<String> {
        source
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    return None;
                }
                line.split_once('=').map(|(key, _)| key.trim().to_string())
            })
            .collect()
    }

    #[test]
    fn regional_english_negotiates_to_the_fallback() {
        use i18n_embed::unic_langid::LanguageIdentifier;

        let loader: FluentLanguageLoader = fluent_language_loader!();
        loader.load_fallback_language(&Localizations).expect("load fallback");
        let localizer = DefaultLocalizer::new(&loader, &Localizations);
        let requested: [LanguageIdentifier; 1] =
            ["en-US".parse().expect("en-US is a valid language id")];
        let selected = localizer.select(&requested).expect("en-US resolves to en");
        assert!(selected.iter().any(|language| *language == "en"));
        assert_eq!(loader.get("tui-label-categories"), "CATEGORIES");
    }

    fn plain(text: &str) -> String {
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn formatted_messages_resolve_their_arguments() {
        assert_eq!(
            plain(&crate::fl!("tui-term-too-small-detail", minimum = "45x15", current = "40x12")),
            "Minimum 45x15 | Current 40x12"
        );
        assert_eq!(
            plain(&crate::fl!("tui-detected-spotify", version = "1.2.3")),
            "detected Spotify 1.2.3"
        );
        assert_eq!(
            plain(&crate::fl!("tui-using-hook-set", version = "2.0.0", label = "v8")),
            "using hook set v2.0.0 (v8)"
        );
        assert_eq!(
            plain(&crate::fl!("tui-no-hook-set", version = "1.2.3")),
            "no hook set supports Spotify 1.2.3. Available sets require different Spotify versions"
        );
        assert_eq!(
            plain(&crate::fl!("tui-hook-fetch-failed", error = "offline")),
            "failed to fetch hook sets: offline"
        );
    }

    #[test]
    fn chinese_catalog_loads_and_resolves() {
        use i18n_embed::unic_langid::LanguageIdentifier;

        let loader: FluentLanguageLoader = fluent_language_loader!();
        loader.load_fallback_language(&Localizations).expect("load fallback");
        let localizer = DefaultLocalizer::new(&loader, &Localizations);
        let requested: [LanguageIdentifier; 1] =
            ["zh-CN".parse().expect("zh-CN is a valid language id")];
        let selected = localizer.select(&requested).expect("zh-CN loads");
        assert!(selected.iter().any(|language| *language == "zh-CN"));
        assert_eq!(loader.get("tui-label-categories"), "分类");
        assert_eq!(loader.get("tui-mn-cat-pkg"), "模块");
        assert_eq!(loader.get("hooks-manifest-empty"), "钩子清单为空或无法获取");
    }

    #[test]
    fn every_locale_defines_the_same_keys() {
        let fallback = Localizations::get("en/spicetify.ftl").expect("en catalog");
        let fallback = Keys::new(&fallback);

        let locales: Vec<_> =
            Localizations::iter().filter(|path| path.ends_with("spicetify.ftl")).collect();
        assert!(!locales.is_empty(), "no localization catalogs embedded");

        for path in locales {
            let file = Localizations::get(&path).expect("embedded catalog");
            let catalog = Keys::new(&file);
            assert_eq!(catalog.0, fallback.0, "locale {path} does not match the fallback key set");
        }
    }

    struct Keys(BTreeSet<String>);

    impl Keys {
        fn new(file: &rust_embed::EmbeddedFile) -> Self {
            let source = std::str::from_utf8(file.data.as_ref()).expect("catalogs are utf-8");
            Self(keys(source))
        }
    }
}
