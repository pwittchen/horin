//! Localization infrastructure (upstream issue #1). Uses the same `locales/*.json` catalogs as
//! the TypeScript frontend: stable dotted message IDs, English as the source of truth and
//! fallback, and `zh-CN` holding only overrides.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::config::Config;

const EN: &str = include_str!("../../locales/en.json");
const ZH_CN: &str = include_str!("../../locales/zh-CN.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    ZhCN,
}

impl Language {
    fn from_u8(v: u8) -> Self {
        if v == 1 { Self::ZhCN } else { Self::En }
    }

    const fn as_u8(self) -> u8 {
        match self {
            Self::En => 0,
            Self::ZhCN => 1,
        }
    }
}

/// `[ui] language`: follow the Mac, or force one of the bundled catalogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pref {
    System,
    En,
    ZhCN,
}

impl Pref {
    pub fn parse(s: &str) -> Self {
        match s {
            "en" => Self::En,
            "zh-CN" => Self::ZhCN,
            _ => Self::System,
        }
    }

    /// `system` resolves to `zh-CN` for a Simplified Chinese Mac and `en` for everything else,
    /// including Traditional Chinese locales without an explicit `Hans` subtag.
    pub fn resolve(self, system_locale: &str) -> Language {
        if self == Self::ZhCN {
            return Language::ZhCN;
        }
        if self != Self::System {
            return Language::En;
        }
        let locale = system_locale.to_ascii_lowercase();
        let subtags: Vec<&str> = locale.split(['-', '_']).collect();
        let simplified = subtags.first().is_some_and(|p| *p == "zh")
            && (subtags.contains(&"hans")
                || !subtags
                    .iter()
                    .any(|s| matches!(*s, "hant" | "tw" | "hk" | "mo")));
        if simplified {
            Language::ZhCN
        } else {
            Language::En
        }
    }
}

pub struct Catalogs {
    en: HashMap<String, String>,
    zh_cn: HashMap<String, String>,
}

impl Catalogs {
    fn from_strings(en: &'static str, zh_cn: &'static str) -> Self {
        Self {
            en: serde_json::from_str(en).expect("invalid locales/en.json"),
            zh_cn: serde_json::from_str(zh_cn).expect("invalid locales/zh-CN.json"),
        }
    }

    fn get(&self, language: Language, key: &'static str) -> &str {
        let zh = if language == Language::ZhCN {
            self.zh_cn.get(key).map(String::as_str)
        } else {
            None
        };
        zh.or_else(|| self.en.get(key).map(String::as_str))
            .unwrap_or(key)
    }
}

static CATALOGS: LazyLock<Catalogs> = LazyLock::new(|| Catalogs::from_strings(EN, ZH_CN));
static ACTIVE: AtomicU8 = AtomicU8::new(Language::En.as_u8());

/// Sets the active language from `[ui] language` and the Mac's locale.
pub fn set_from_config(cfg: &Config) {
    let language = Pref::parse(&cfg.ui.language).resolve(&crate::clock::system_locale());
    ACTIVE.store(language.as_u8(), Ordering::Relaxed);
}

#[allow(dead_code)] // Public API for the UI, menu, notification and CLI localization PRs.
pub fn language() -> Language {
    Language::from_u8(ACTIVE.load(Ordering::Relaxed))
}

/// Looks up a stable message ID in the active catalog, falling back to English, then to `key`.
#[allow(dead_code)] // Wired up by the subsequent localization PRs.
pub fn tr(key: &'static str) -> &'static str {
    CATALOGS.get(language(), key)
}

/// Looks up a message ID and substitutes `{name}` placeholders; unknown ones stay as-is.
#[allow(dead_code)] // Wired up by the subsequent localization PRs.
pub fn tf(key: &'static str, vars: &[(&str, &str)]) -> String {
    interpolate(tr(key), vars)
}

fn interpolate(template: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let Some(end) = rest.find('}') else {
            out.push('{');
            break;
        };
        let name = &rest[..end];
        if let Some((_, value)) = vars.iter().find(|(k, _)| *k == name) {
            out.push_str(value);
        } else {
            out.push('{');
            out.push_str(name);
            out.push('}');
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogs() -> Catalogs {
        Catalogs::from_strings(
            r#"{"menu.file":"File","alert.in":"in {n} min"}"#,
            r#"{"menu.file":"文件"}"#,
        )
    }

    #[test]
    fn resolves_system_language() {
        assert_eq!(Pref::System.resolve("zh-Hans-US"), Language::ZhCN);
        assert_eq!(Pref::System.resolve("zh_CN"), Language::ZhCN);
        assert_eq!(Pref::System.resolve("zh"), Language::ZhCN);
        assert_eq!(Pref::System.resolve("zh-Hans-TW"), Language::ZhCN);
        // Traditional Chinese locales fall back to English unless `Hans` is explicit.
        assert_eq!(Pref::System.resolve("zh-Hant-TW"), Language::En);
        assert_eq!(Pref::System.resolve("zh-TW"), Language::En);
        assert_eq!(Pref::System.resolve("zh-HK"), Language::En);
        assert_eq!(Pref::System.resolve("zh-MO"), Language::En);
        assert_eq!(Pref::System.resolve("zh-Hant-CN"), Language::En);
        assert_eq!(Pref::System.resolve("de-DE"), Language::En);
        assert_eq!(Pref::System.resolve("en-US"), Language::En);
        assert_eq!(Pref::En.resolve("zh-Hans-US"), Language::En);
        assert_eq!(Pref::ZhCN.resolve("de-DE"), Language::ZhCN);
        assert_eq!(Pref::parse("zh-CN"), Pref::ZhCN);
        assert_eq!(Pref::parse("en"), Pref::En);
        assert_eq!(Pref::parse("nope"), Pref::System);
    }

    #[test]
    fn parses_escaped_catalog_values() {
        let c = Catalogs::from_strings(
            r#"{"alert.escape":"Line 1\n\"quoted\"\u00a0done"}"#,
            r#"{"alert.escape":"第一行\n\"引用\"\u00a0完成"}"#,
        );
        assert_eq!(
            c.get(Language::En, "alert.escape"),
            "Line 1\n\"quoted\"\u{00a0}done"
        );
        assert_eq!(
            c.get(Language::ZhCN, "alert.escape"),
            "第一行\n\"引用\"\u{00a0}完成"
        );
    }

    #[test]
    fn falls_back_from_overrides_to_english_to_key() {
        let c = catalogs();
        assert_eq!(c.get(Language::ZhCN, "menu.file"), "文件");
        assert_eq!(c.get(Language::ZhCN, "alert.in"), "in {n} min");
        assert_eq!(c.get(Language::ZhCN, "menu.missing"), "menu.missing");
        assert_eq!(c.get(Language::En, "menu.file"), "File");
    }

    #[test]
    fn interpolates_named_placeholders() {
        assert_eq!(interpolate("in {n} min", &[("n", "5")]), "in 5 min");
        assert_eq!(
            interpolate("{a} and {b}", &[("a", "x"), ("b", "y")]),
            "x and y"
        );
        assert_eq!(interpolate("in {n} min", &[]), "in {n} min");
        assert_eq!(interpolate("in {n} min", &[("other", "5")]), "in {n} min");
        assert_eq!(interpolate("unclosed {n", &[("n", "5")]), "unclosed {n");
    }

    #[test]
    fn bundled_catalogs_parse() {
        assert_eq!(tr("settings.appearance.language"), "Language");
        assert_eq!(tr("settings.appearance.language.system"), "System");
        assert_eq!(tf("settings.appearance.language", &[]), "Language");
    }

    #[test]
    fn config_language_is_validated() {
        assert_eq!(crate::config::parse("").unwrap().ui.language, "system");
        assert_eq!(
            crate::config::parse("[ui]\nlanguage = \"zh-CN\"\n")
                .unwrap()
                .ui
                .language,
            "zh-CN"
        );
        assert_eq!(
            crate::config::parse("[ui]\nlanguage = \"fr\"\n")
                .unwrap()
                .ui
                .language,
            "system"
        );
    }
}
