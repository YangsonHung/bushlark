use std::{collections::HashMap, sync::LazyLock};

use serde::{Deserialize, Deserializer, Serialize};

pub type Translate = fn(&'static str, &'static str) -> &'static str;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Locale {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "zh-CN")]
    Simplified,
    #[serde(rename = "zh-TW")]
    Traditional,
    #[serde(rename = "ja")]
    Japanese,
    #[serde(rename = "ko")]
    Korean,
    #[serde(rename = "de")]
    German,
    #[serde(rename = "fr")]
    French,
    #[serde(rename = "es")]
    Spanish,
    #[serde(rename = "pt-BR")]
    Portuguese,
}

// Older settings stored a boolean named `chinese`.
pub(super) fn read_locale<'de, D: Deserializer<'de>>(input: D) -> Result<Locale, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Locale(Locale),
        Chinese(bool),
    }

    Ok(match Saved::deserialize(input)? {
        Saved::Locale(locale) => locale,
        Saved::Chinese(true) => Locale::Simplified,
        Saved::Chinese(false) => Locale::English,
    })
}

// Keep the existing English and Chinese text at each call site. Additional
// catalogs share the English keys and are loaded once, on first use.
macro_rules! catalog {
    ($file:literal) => {
        |english, _| {
            static MESSAGES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
                serde_json::from_str(include_str!(concat!(
                    "../../resources/locales/",
                    $file,
                    ".json"
                )))
                .expect(concat!("invalid ", $file, " catalog"))
            });
            MESSAGES.get(english).map_or(english, String::as_str)
        }
    };
}

impl Locale {
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::English, "English"),
        (Self::Simplified, "简体中文"),
        (Self::Traditional, "繁體中文"),
        (Self::Japanese, "日本語"),
        (Self::Korean, "한국어"),
        (Self::German, "Deutsch"),
        (Self::French, "Français"),
        (Self::Spanish, "Español"),
        (Self::Portuguese, "Português (Brasil)"),
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Simplified => "zh-CN",
            Self::Traditional => "zh-TW",
            Self::Japanese => "ja",
            Self::Korean => "ko",
            Self::German => "de",
            Self::French => "fr",
            Self::Spanish => "es",
            Self::Portuguese => "pt-BR",
        }
    }

    pub fn translator(self) -> Translate {
        match self {
            Self::English => |english, _| english,
            Self::Simplified => |_, chinese| chinese,
            Self::Traditional => catalog!("zh-TW"),
            Self::Japanese => catalog!("ja"),
            Self::Korean => catalog!("ko"),
            Self::German => catalog!("de"),
            Self::French => catalog!("fr"),
            Self::Spanish => catalog!("es"),
            Self::Portuguese => catalog!("pt-BR"),
        }
    }
}
