// Localization infrastructure (upstream issue #1). Messages use stable dotted IDs in
// `locales/en.json` (source of truth and fallback) and `locales/zh-CN.json` (overrides only).
// Both this module and `core/src/i18n.rs` read the exact same files.

import en from "../locales/en.json";
import zhCN from "../locales/zh-CN.json";

export type LanguagePref = "system" | "en" | "zh-CN";
export type Language = "en" | "zh-CN";
export type Catalog = Record<string, string>;
export type Catalogs = Record<Language, Catalog>;
export type Vars = Record<string, string | number>;

/** The catalogs bundled into the app. */
export const CATALOGS: Catalogs = { en, "zh-CN": zhCN };

/** Substitutes `{name}` placeholders; unknown placeholders are left intact. */
export function interpolate(template: string, vars?: Vars): string {
  if (!vars) return template;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : match,
  );
}

/** Pure lookup: selected catalog → English catalog → the key itself. */
export function lookup(catalogs: Catalogs, language: Language, key: string, vars?: Vars): string {
  const template = catalogs[language]?.[key] ?? catalogs.en[key] ?? key;
  return interpolate(template, vars);
}

/** `system` follows the Mac's preferred language; Traditional Chinese and anything else fall back to English. */
export function resolveLanguage(pref: LanguagePref, systemLocale: string): Language {
  if (pref !== "system") return pref;
  const parts = systemLocale.toLowerCase().split(/[-_]/);
  if (parts[0] !== "zh") return "en";
  if (parts.includes("hans")) return "zh-CN";
  return parts.some((p) => ["hant", "tw", "hk", "mo"].includes(p)) ? "en" : "zh-CN";
}

let pref: LanguagePref = "system";
let systemLocale = "en-US";

/** The Mac's language and region, e.g. `zh-Hans-US`, from the Rust boot payload. */
export function setSystemLocale(locale: string): void {
  systemLocale = locale;
}

/** `[ui] language`; unknown values behave like `system`. */
export function setLanguage(next: string): void {
  pref = next === "system" || next === "en" || next === "zh-CN" ? next : "system";
}

export function languagePref(): LanguagePref {
  return pref;
}

export function activeLanguage(): Language {
  return resolveLanguage(pref, systemLocale);
}

/** Translates a stable message ID using the active language. */
export function t(key: string, vars?: Vars): string {
  return lookup(CATALOGS, activeLanguage(), key, vars);
}
