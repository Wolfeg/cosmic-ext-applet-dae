// SPDX-License-Identifier: GPL-3.0-only

//! Provides localization support for this crate.

use std::sync::LazyLock;

use i18n_embed::{
    DefaultLocalizer, LanguageLoader, Localizer,
    fluent::{FluentLanguageLoader, fluent_language_loader},
    unic_langid::LanguageIdentifier,
};
use rust_embed::RustEmbed;

/// Applies the requested language(s) to requested translations from the `fl!()` macro.
pub fn init(requested_languages: &[LanguageIdentifier]) {
    if let Err(why) = localizer().select(requested_languages) {
        tracing::warn!(%why, "error while loading fluent localizations");
    }
    LANGUAGE_LOADER.set_use_isolating(false);
}

/// Gets the `Localizer` used for localizing this crate.
#[must_use]
pub fn localizer() -> Box<dyn Localizer> {
    Box::from(DefaultLocalizer::new(&*LANGUAGE_LOADER, &Localizations))
}

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader: FluentLanguageLoader = fluent_language_loader!();

    loader
        .load_fallback_language(&Localizations)
        .expect("Error while loading fallback language");
    loader.set_use_isolating(false);

    loader
});

/// Requests a localized string by ID from the `i18n/` directory.
#[macro_export]
macro_rules! fl {
    ($message_id:literal) => {{
        i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id)
    }};

    ($message_id:literal, $($args:tt)*) => {{
        i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id, $($args)*)
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_lang(tag: &str) -> FluentLanguageLoader {
        let loader: FluentLanguageLoader = fluent_language_loader!();
        let lang: LanguageIdentifier = tag.parse().expect("valid lang tag");
        loader
            .load_languages(&Localizations, &[lang])
            .expect("load language");
        loader.set_use_isolating(false);
        loader
    }

    #[test]
    fn formats_russian_and_english_node_plurals() {
        let ru = load_lang("ru");
        for (n, expected) in [
            (0_u64, "0 нод"),
            (1, "1 нода"),
            (2, "2 ноды"),
            (4, "4 ноды"),
            (5, "5 нод"),
            (11, "11 нод"),
            (13, "13 нод"),
            (21, "21 нода"),
            (22, "22 ноды"),
        ] {
            assert_eq!(i18n_embed_fl::fl!(ru, "providers-nodes", count = n), expected);
        }

        let en = load_lang("en");
        for (n, expected) in [
            (0_u64, "0 nodes"),
            (1, "1 node"),
            (2, "2 nodes"),
            (13, "13 nodes"),
        ] {
            assert_eq!(i18n_embed_fl::fl!(en, "providers-nodes", count = n), expected);
        }
    }
}
