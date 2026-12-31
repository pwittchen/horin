import { afterEach, describe, expect, it } from "vitest";
import {
  CATALOGS,
  activeLanguage,
  interpolate,
  languagePref,
  lookup,
  resolveLanguage,
  setLanguage,
  setSystemLocale,
  t,
  type Catalogs,
} from "./i18n";

afterEach(() => {
  setSystemLocale("en-US");
  setLanguage("system");
});

describe("resolveLanguage", () => {
  it("follows the Mac's language in system mode", () => {
    expect(resolveLanguage("system", "zh-Hans-US")).toBe("zh-CN");
    expect(resolveLanguage("system", "zh_CN")).toBe("zh-CN");
    expect(resolveLanguage("system", "zh")).toBe("zh-CN");
    expect(resolveLanguage("system", "zh-Hans-TW")).toBe("zh-CN");
    expect(resolveLanguage("system", "de-DE")).toBe("en");
    expect(resolveLanguage("system", "en-US")).toBe("en");
  });

  it("falls back to English for Traditional Chinese locales", () => {
    expect(resolveLanguage("system", "zh-Hant-TW")).toBe("en");
    expect(resolveLanguage("system", "zh-TW")).toBe("en");
    expect(resolveLanguage("system", "zh-HK")).toBe("en");
    expect(resolveLanguage("system", "zh-MO")).toBe("en");
    expect(resolveLanguage("system", "zh-Hant-CN")).toBe("en");
  });

  it("honours an explicit choice", () => {
    expect(resolveLanguage("en", "zh-Hans-US")).toBe("en");
    expect(resolveLanguage("zh-CN", "de-DE")).toBe("zh-CN");
  });
});

const SAMPLE: Catalogs = {
  en: { "menu.file": "File", "alert.in": "in {n} min" },
  "zh-CN": { "menu.file": "文件" },
};

describe("lookup", () => {
  it("prefers the selected catalog, then English, then the key", () => {
    expect(lookup(SAMPLE, "zh-CN", "menu.file")).toBe("文件");
    expect(lookup(SAMPLE, "zh-CN", "alert.in", { n: 5 })).toBe("in 5 min");
    expect(lookup(SAMPLE, "zh-CN", "menu.missing")).toBe("menu.missing");
    expect(lookup(SAMPLE, "en", "menu.file")).toBe("File");
  });

  it("interpolates named placeholders", () => {
    expect(interpolate("in {n} min", { n: 5 })).toBe("in 5 min");
    expect(interpolate("{a} and {b}", { a: "x", b: "y" })).toBe("x and y");
    expect(interpolate("in {n} min", {})).toBe("in {n} min");
    expect(interpolate("in {n} min")).toBe("in {n} min");
  });
});

describe("bundled catalogs and active language", () => {
  it("keeps every zh-CN key in the English catalog", () => {
    for (const key of Object.keys(CATALOGS["zh-CN"])) {
      expect(Object.prototype.hasOwnProperty.call(CATALOGS.en, key)).toBe(true);
    }
  });

  it("uses Simplified Chinese overrides and falls back to English", () => {
    expect(t("settings.appearance.language")).toBe("Language");
    expect(t("not.a.key")).toBe("not.a.key");

    setLanguage("zh-CN");
    expect(t("settings.appearance.language")).toBe("语言");
    expect(t("settings.appearance.language.system")).toBe("跟随系统");
    expect(t("settings.appearance.language.en")).toBe("English");
    expect(t("settings.appearance.language.zh_cn")).toBe("简体中文");
    expect(t("not.a.key")).toBe("not.a.key");
  });

  it("switches language at runtime", () => {
    setSystemLocale("zh-Hans-US");
    setLanguage("system");
    expect(activeLanguage()).toBe("zh-CN");
    expect(languagePref()).toBe("system");
    expect(t("settings.appearance.language")).toBe("语言");

    setLanguage("en");
    expect(activeLanguage()).toBe("en");
    expect(languagePref()).toBe("en");

    setLanguage("unexpected");
    expect(languagePref()).toBe("system");
    expect(activeLanguage()).toBe("zh-CN");
  });
});
