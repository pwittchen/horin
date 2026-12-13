// Dates and times in the system time zone: formatting, locale preferences, week math and
// parsing what people type (SPEC.md §6.1, §5.3, §8.1). Built on Intl only.

import type { Config } from "./api";

export const MINUTE = 60_000;
export const HOUR = 60 * MINUTE;
export const DAY = 24 * HOUR;

/** Locale-derived preferences, overridable in config. */
export interface Prefs {
  /** 0 = Sunday … 6 = Saturday. */
  firstDay: number;
  hour12: boolean;
  weekNumbers: boolean;
  /** How a date is written; "system" follows the locale. */
  dateFormat: DateFormat;
}

/** The date formats of `[view] date_format`; "system" follows the locale. */
export const DATE_FORMATS = ["YYYY-MM-DD", "DD.MM.YYYY", "DD/MM/YYYY", "MM/DD/YYYY", "D MMM YYYY", "MMM D, YYYY"] as const;
export type DateFormat = "system" | (typeof DATE_FORMATS)[number];

export const prefs: Prefs = { firstDay: 1, hour12: false, weekNumbers: false, dateFormat: "system" };

/** The Mac's language and region (`de-DE`), from the backend: the web view only knows the
 *  languages horin is translated into, so on a German Mac it says `en-US`. Undefined until
 *  set: the web view's own. */
let systemLocale: string | undefined;

/** Uses `tag` for dates written the system's way; an invalid tag is ignored. */
export function setLocale(tag: string | null | undefined): void {
  let next: string | undefined;
  try {
    next = tag ? Intl.getCanonicalLocales(tag)[0] : undefined;
  } catch {
    next = undefined;
  }
  if (next === systemLocale) return;
  systemLocale = next;
  fmtCache.clear();
}

/** The locale dates follow: the Mac's, else the web view's. */
export function locale(): string {
  return systemLocale ?? navigator.language;
}

interface WeekInfo {
  firstDay: number;
}

/** The locale's first day of the week, 0 = Sunday. */
export function localeFirstDay(tag = locale()): number {
  try {
    const loc = new Intl.Locale(tag) as Intl.Locale & { weekInfo?: WeekInfo; getWeekInfo?: () => WeekInfo };
    const info = loc.getWeekInfo?.() ?? loc.weekInfo;
    if (info?.firstDay) return info.firstDay % 7;
  } catch {
    // fall through
  }
  return /^en-(US|CA)|^ja|^ko|^zh-TW|^he|^pt-BR/.test(tag) ? 0 : 1;
}

export function applyPrefs(cfg: Config): void {
  const fd = cfg.view.first_day_of_week;
  prefs.firstDay = fd === "monday" ? 1 : fd === "sunday" ? 0 : fd === "saturday" ? 6 : localeFirstDay();
  const tf = cfg.view.time_format;
  prefs.hour12 = tf === "12h";
  prefs.weekNumbers = cfg.view.show_week_numbers;
  const df = cfg.view.date_format;
  prefs.dateFormat = (DATE_FORMATS as readonly string[]).includes(df) ? df : "system";
}

// ---- day math (local time) ----

export function startOfDay(d: Date | number): Date {
  const x = new Date(d);
  x.setHours(0, 0, 0, 0);
  return x;
}

export function addDays(d: Date, n: number): Date {
  const x = new Date(d);
  x.setDate(x.getDate() + n);
  return x;
}

export function addMonths(d: Date, n: number): Date {
  const x = new Date(d);
  const day = x.getDate();
  x.setDate(1);
  x.setMonth(x.getMonth() + n);
  const last = new Date(x.getFullYear(), x.getMonth() + 1, 0).getDate();
  x.setDate(Math.min(day, last));
  return x;
}

export function startOfWeek(d: Date, firstDay = prefs.firstDay): Date {
  const x = startOfDay(d);
  const diff = (x.getDay() - firstDay + 7) % 7;
  return addDays(x, -diff);
}

export function startOfMonth(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), 1);
}

export function sameDay(a: Date | number, b: Date | number): boolean {
  const x = new Date(a);
  const y = new Date(b);
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate();
}

export function isWeekend(d: Date): boolean {
  return d.getDay() === 0 || d.getDay() === 6;
}

/** The heading an upcoming event starting at `start` falls under, seen from `now`: "Today",
 *  "Tomorrow", "This weekend", "Later this week", "Next week", "Later this month" or "Later".
 *  An event already under way counts as today. The weekend is the coming Saturday and Sunday
 *  (just Sunday on a Sunday); weeks start on `prefs.firstDay`. */
export function upcomingGroup(start: number, now: number): string {
  const today = startOfDay(now);
  const day = startOfDay(Math.max(start, now));
  const days = Math.round((day.getTime() - today.getTime()) / DAY);
  if (days <= 0) return "Today";
  if (days === 1) return "Tomorrow";
  const dow = today.getDay();
  const weekend = dow === 0 ? today : addDays(today, 6 - dow);
  if (day >= weekend && day < addDays(weekend, dow === 0 ? 1 : 2)) return "This weekend";
  const nextWeek = addDays(startOfWeek(today), 7);
  if (day < nextWeek) return "Later this week";
  if (day < addDays(nextWeek, 7)) return "Next week";
  if (day.getFullYear() === today.getFullYear() && day.getMonth() === today.getMonth()) return "Later this month";
  return "Later";
}

/** `YYYY-MM-DD` */
export function isoDate(d: Date | number): string {
  const x = new Date(d);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${x.getFullYear()}-${p(x.getMonth() + 1)}-${p(x.getDate())}`;
}

export function parseIsoDate(s: string): Date | null {
  const m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s.trim());
  if (!m) return null;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return d.getMonth() === Number(m[2]) - 1 ? d : null;
}

/** ISO 8601 week number. */
export function weekNumber(d: Date): number {
  const x = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  const day = x.getUTCDay() || 7;
  x.setUTCDate(x.getUTCDate() + 4 - day);
  const yearStart = new Date(Date.UTC(x.getUTCFullYear(), 0, 1));
  return Math.ceil(((x.getTime() - yearStart.getTime()) / DAY + 1) / 7);
}

/** Minutes since local midnight. */
export function minutesOfDay(ms: number): number {
  const d = new Date(ms);
  return d.getHours() * 60 + d.getMinutes();
}

/** `ms` of `day` at `minutes` past midnight (local, DST-aware). */
export function atMinutes(day: Date, minutes: number): number {
  const d = startOfDay(day);
  d.setHours(0, minutes, 0, 0);
  return d.getTime();
}

// ---- formatting ----

const fmtCache = new Map<string, Intl.DateTimeFormat>();
function fmt(options: Intl.DateTimeFormatOptions, key: string): Intl.DateTimeFormat {
  const k = `${key}|${prefs.hour12}`;
  let f = fmtCache.get(k);
  if (!f) {
    f = new Intl.DateTimeFormat(systemLocale, options);
    fmtCache.set(k, f);
  }
  return f;
}

/** "14:00" / "2:00 PM"; "2 PM" with `short` when on the hour (12h). */
export function formatTime(ms: number, short = false): string {
  const d = new Date(ms);
  if (!prefs.hour12) {
    return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  }
  const h = d.getHours() % 12 || 12;
  const ampm = d.getHours() < 12 ? "AM" : "PM";
  if (short && d.getMinutes() === 0) return `${h} ${ampm}`;
  return `${h}:${String(d.getMinutes()).padStart(2, "0")} ${ampm}`;
}

/** Hour label of the time grid: "09" / "9 AM". */
export function hourLabel(hour: number): string {
  if (!prefs.hour12) return String(hour).padStart(2, "0");
  if (hour === 0) return "12 AM";
  if (hour === 12) return "Noon";
  return `${hour % 12} ${hour < 12 ? "AM" : "PM"}`;
}

export function formatDuration(ms: number): string {
  const m = Math.round(ms / MINUTE);
  const h = Math.floor(m / 60);
  const r = m % 60;
  if (h === 0) return `${r}m`;
  if (r === 0) return `${h}h`;
  return `${h}h ${r}m`;
}

const MONTH_NAMES = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const WEEKDAY_NAMES = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/** A date in the chosen format: "24.12.2026", or "24.12." without its year (ISO keeps it).
 *  Null when the format is "system". */
function patterned(x: Date, withYear: boolean): string | null {
  const p = (n: number) => String(n).padStart(2, "0");
  const [y, m, d] = [x.getFullYear(), x.getMonth(), x.getDate()];
  switch (prefs.dateFormat) {
    case "YYYY-MM-DD":
      return isoDate(x);
    case "DD.MM.YYYY":
      return withYear ? `${p(d)}.${p(m + 1)}.${y}` : `${p(d)}.${p(m + 1)}.`;
    case "DD/MM/YYYY":
      return withYear ? `${p(d)}/${p(m + 1)}/${y}` : `${p(d)}/${p(m + 1)}`;
    case "MM/DD/YYYY":
      return withYear ? `${p(m + 1)}/${p(d)}/${y}` : `${p(m + 1)}/${p(d)}`;
    case "D MMM YYYY":
      return withYear ? `${d} ${MONTH_NAMES[m]} ${y}` : `${d} ${MONTH_NAMES[m]}`;
    case "MMM D, YYYY":
      return withYear ? `${MONTH_NAMES[m]} ${d}, ${y}` : `${MONTH_NAMES[m]} ${d}`;
    default:
      return null;
  }
}

/** A date with its year and no weekday: "Dec 24, 2026", or as `[view] date_format` has it. */
export function formatDate(d: Date | number): string {
  const x = new Date(d);
  return patterned(x, true) ?? fmt({ month: "short", day: "numeric", year: "numeric" }, "date").format(x);
}

/** A date as a text field holds it: the chosen format, `YYYY-MM-DD` when that is "system".
 *  `parseDate` reads it back. */
export function dateInput(d: Date | number): string {
  const x = new Date(d);
  return patterned(x, true) ?? isoDate(x);
}

/** What a date field shows while empty: the chosen format, e.g. "DD.MM.YYYY". */
export function datePlaceholder(): string {
  return prefs.dateFormat === "system" ? "YYYY-MM-DD" : prefs.dateFormat;
}

/** "Tue, Dec 1", or the weekday and the chosen date format: "Tue, 01.12." */
export function formatDay(d: Date | number, withYear = false): string {
  const x = new Date(d);
  const own = patterned(x, withYear);
  // A month spelled in English takes an English weekday; digits keep the locale's.
  if (own !== null) return `${/[a-z]/i.test(own) ? WEEKDAY_NAMES[x.getDay()] : weekdayShort(x)}, ${own}`;
  return withYear
    ? fmt({ weekday: "short", month: "short", day: "numeric", year: "numeric" }, "dayY").format(d)
    : fmt({ weekday: "short", month: "short", day: "numeric" }, "day").format(d);
}

export function formatMonthYear(d: Date): string {
  return fmt({ month: "long", year: "numeric" }, "my").format(d);
}

export function monthLong(d: Date): string {
  return fmt({ month: "long" }, "ml").format(d);
}

export function monthShort(d: Date): string {
  return fmt({ month: "short" }, "ms").format(d);
}

export function weekdayShort(d: Date): string {
  return fmt({ weekday: "short" }, "wds").format(d);
}

export function weekdayNarrow(d: Date): string {
  return fmt({ weekday: "narrow" }, "wdn").format(d);
}

/** "Tue, Dec 1 · 14:00 – 15:00 (1h)" (SPEC.md §6.5). */
export function formatWhen(e: { start: number; end: number; all_day: boolean }): string {
  if (e.all_day) {
    const last = addDays(new Date(e.end), -1);
    return sameDay(e.start, last) ? `${formatDay(e.start)} · All day` : `${formatDay(e.start)} – ${formatDay(last)} · All day`;
  }
  if (sameDay(e.start, e.end - 1)) {
    return `${formatDay(e.start)} · ${formatTime(e.start)} – ${formatTime(e.end)} (${formatDuration(e.end - e.start)})`;
  }
  return `${formatDay(e.start)} ${formatTime(e.start)} – ${formatDay(e.end)} ${formatTime(e.end)}`;
}

/** `formatWhen` in two lines, the dates then the hours: ["Tue, Dec 1", "11:00 – 11:30 (30m)"]. */
export function whenLines(e: { start: number; end: number; all_day: boolean }): [string, string] {
  if (e.all_day) {
    const last = addDays(new Date(e.end), -1);
    return [sameDay(e.start, last) ? formatDay(e.start) : `${formatDay(e.start)} – ${formatDay(last)}`, "All day"];
  }
  const times = `${formatTime(e.start)} – ${formatTime(e.end)} (${formatDuration(e.end - e.start)})`;
  if (sameDay(e.start, e.end - 1)) return [formatDay(e.start), times];
  return [`${formatDay(e.start)} – ${formatDay(e.end)}`, times];
}

/** The title bar's period: "December 2026", or "Nov – Dec 2026" for a week over two months. */
export function periodTitle(first: Date, last: Date): string {
  if (first.getMonth() === last.getMonth() && first.getFullYear() === last.getFullYear()) {
    return formatMonthYear(first);
  }
  if (first.getFullYear() === last.getFullYear()) {
    return `${monthShort(first)} – ${monthShort(last)} ${last.getFullYear()}`;
  }
  return `${monthShort(first)} ${first.getFullYear()} – ${monthShort(last)} ${last.getFullYear()}`;
}

/** Time in another zone, e.g. for the secondary time column: "15" or "3 PM". */
export function hourIn(ms: number, zone: string): string {
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: zone,
      hour: "numeric",
      minute: "2-digit",
      hourCycle: prefs.hour12 ? "h12" : "h23",
    }).formatToParts(ms);
    const h = Number(parts.find((p) => p.type === "hour")?.value ?? 0);
    const m = parts.find((p) => p.type === "minute")?.value ?? "00";
    const pm = parts.find((p) => p.type === "dayPeriod")?.value ?? "";
    if (prefs.hour12) return m === "00" ? `${h} ${pm}` : `${h}:${m} ${pm}`;
    return m === "00" ? String(h).padStart(2, "0") : `${String(h).padStart(2, "0")}:${m}`;
  } catch {
    return "";
  }
}

/** Short zone label, e.g. "EST" or "GMT-5". */
export function zoneLabel(zone: string, at = Date.now()): string {
  try {
    const part = new Intl.DateTimeFormat("en-US", { timeZone: zone, timeZoneName: "short" })
      .formatToParts(at)
      .find((p) => p.type === "timeZoneName");
    return part?.value ?? zone;
  } catch {
    return zone;
  }
}

// ---- parsing ----

/**
 * A typed time as minutes past midnight: `9`, `930`, `9:30`, `9:30p`, `14`, `2pm`, `12a`.
 * Null when it isn't a time.
 */
export function parseTime(text: string): number | null {
  const s = text.trim().toLowerCase().replace(/\s+/g, "").replace(/\./g, "");
  const m = /^(\d{1,2})(?::?(\d{2}))?(a|am|p|pm)?$/.exec(s);
  if (!m) return null;
  let h = Number(m[1]);
  const min = m[2] ? Number(m[2]) : 0;
  const ap = m[3];
  if (min > 59) return null;
  if (ap) {
    if (h < 1 || h > 12) return null;
    if (h === 12) h = 0;
    if (ap.startsWith("p")) h += 12;
  } else if (h > 24 || (h === 24 && min > 0)) {
    return null;
  }
  return h * 60 + min;
}

const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const WEEKDAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

function monthIndex(word: string): number {
  return word.length >= 3 ? MONTHS.findIndex((m) => word.startsWith(m)) : -1;
}

function weekdayIndex(word: string): number {
  return word.length >= 2 ? WEEKDAYS.findIndex((w) => w.startsWith(word.slice(0, 3))) : -1;
}

/**
 * A date typed into Go to Date… or a date field (SPEC.md §5.3): `dec 24`, `24 dec`,
 * `2026-12-24`, `12/24`, `24.12.2026`, `+3d`, `-2w`, `+1m`, `today`, `tomorrow`, `yesterday`,
 * `mon`, `next mon`, `last fri`. Whether `1/2` is the 1st of February or January 2nd follows
 * `[view] date_format`, and the locale when that is "system".
 */
export function parseDate(text: string, today = new Date()): Date | null {
  const s = text.trim().toLowerCase().replace(/,/g, " ").replace(/\s+/g, " ");
  const base = startOfDay(today);
  if (!s) return null;
  if (s === "today" || s === "now") return base;
  if (s === "tomorrow" || s === "tmr") return addDays(base, 1);
  if (s === "yesterday") return addDays(base, -1);
  const iso = parseIsoDate(s);
  if (iso) return iso;
  let m = /^([+-])\s*(\d+)\s*([dwmy]?)$/.exec(s);
  if (m) {
    const n = Number(m[2]) * (m[1] === "-" ? -1 : 1);
    switch (m[3]) {
      case "w":
        return addDays(base, 7 * n);
      case "m":
        return addMonths(base, n);
      case "y":
        return addMonths(base, 12 * n);
      default:
        return addDays(base, n);
    }
  }
  m = /^(next|last|this)?\s*([a-z]+)$/.exec(s);
  if (m && weekdayIndex(m[2]) >= 0 && monthIndex(m[2]) < 0) {
    const wd = weekdayIndex(m[2]);
    let diff = (wd - base.getDay() + 7) % 7;
    if (m[1] === "next") diff = diff === 0 ? 7 : diff;
    if (m[1] === "last") diff = diff === 0 ? -7 : diff - 7;
    return addDays(base, diff);
  }
  // "dec 24", "december 24 2027", "24 dec", "24 december 2027"
  m = /^([a-z]+) (\d{1,2})(?: (\d{4}))?$/.exec(s) ?? null;
  let month = -1;
  let day = 0;
  let year: number | null = null;
  if (m && monthIndex(m[1]) >= 0) {
    month = monthIndex(m[1]);
    day = Number(m[2]);
    year = m[3] ? Number(m[3]) : null;
  } else {
    const n = /^(\d{1,2}) ([a-z]+)(?: (\d{4}))?$/.exec(s);
    if (n && monthIndex(n[2]) >= 0) {
      month = monthIndex(n[2]);
      day = Number(n[1]);
      year = n[3] ? Number(n[3]) : null;
    } else {
      const slash = /^(\d{1,2})[/.](\d{1,2})(?:\.|[/.](\d{2,4}))?$/.exec(s);
      if (slash) {
        // The chosen format decides the order; without one, month first for US-style locales.
        const [a, b] = [Number(slash[1]), Number(slash[2])];
        const f = prefs.dateFormat;
        const us = f === "MM/DD/YYYY" || f === "MMM D, YYYY" || ((f === "system" || f === "YYYY-MM-DD") && localeFirstDay() === 0);
        month = (us ? a : b) - 1;
        day = us ? b : a;
        year = slash[3] ? Number(slash[3].length === 2 ? `20${slash[3]}` : slash[3]) : null;
      } else {
        const onlyMonth = monthIndex(s);
        if (onlyMonth >= 0 && /^[a-z]+$/.test(s)) {
          month = onlyMonth;
          day = 1;
        }
      }
    }
  }
  if (month < 0 || day < 1 || day > 31) return null;
  let y = year ?? base.getFullYear();
  let d = new Date(y, month, day);
  if (d.getMonth() !== month) return null;
  // Without a year, a date more than a month in the past means next year.
  if (year === null && d.getTime() < addMonths(base, -1).getTime()) {
    y += 1;
    d = new Date(y, month, day);
  }
  return d;
}

/** A date field's value: the day, or why it isn't one. */
export type DateField = { date: Date; error: "" } | { date: null; error: string };

/**
 * A date typed into a date field, strictly in the active format (`[view] date_format`;
 * `YYYY-MM-DD` when that is "system"): the full date with its year, leading zeros optional.
 * Another format, a month that doesn't exist or a day the month doesn't have is an error to
 * show. The relative shortcuts of `parseDate` (`today`, `tomorrow`, `+3d`, `fri`, `next mon`)
 * aren't dates in any format and still work.
 */
export function readDateField(text: string, today = new Date()): DateField {
  const s = text.trim().toLowerCase().replace(/\s+/g, " ");
  const format = datePlaceholder();
  const wrong: DateField = { date: null, error: `Enter the date as ${format}, e.g. ${dateInput(new Date(today.getFullYear(), 11, 31))}.` };
  if (!s) return { date: null, error: "Enter a date." };
  if (!/\d/.test(s) || /^[+-]/.test(s)) {
    // No date at all: a shortcut, unless it names a month ("dec" isn't a full date).
    const d = monthIndex(s.split(" ").pop() ?? "") >= 0 ? null : parseDate(s, today);
    return d ? { date: d, error: "" } : wrong;
  }
  let y: number;
  let m: number;
  let d: number;
  let named = "";
  const num = (re: RegExp) => re.exec(s)?.slice(1).map(Number);
  switch (format) {
    case "DD.MM.YYYY":
    case "DD/MM/YYYY": {
      const p = num(format === "DD.MM.YYYY" ? /^(\d{1,2})\.(\d{1,2})\.(\d{4})$/ : /^(\d{1,2})\/(\d{1,2})\/(\d{4})$/);
      if (!p) return wrong;
      [d, m, y] = p;
      break;
    }
    case "MM/DD/YYYY": {
      const p = num(/^(\d{1,2})\/(\d{1,2})\/(\d{4})$/);
      if (!p) return wrong;
      [m, d, y] = p;
      break;
    }
    case "D MMM YYYY":
    case "MMM D, YYYY": {
      const p = format === "D MMM YYYY" ? /^(\d{1,2}) ([a-z]+)\.? (\d{4})$/.exec(s) : /^([a-z]+)\.? (\d{1,2}),? (\d{4})$/.exec(s);
      if (!p) return wrong;
      named = format === "D MMM YYYY" ? p[2] : p[1];
      d = Number(format === "D MMM YYYY" ? p[1] : p[2]);
      y = Number(p[3]);
      m = monthIndex(named) + 1;
      if (m === 0) return { date: null, error: `“${named}” isn't a month. Enter the date as ${format}.` };
      break;
    }
    default: {
      const p = num(/^(\d{4})-(\d{1,2})-(\d{1,2})$/);
      if (!p) return wrong;
      [y, m, d] = p;
    }
  }
  if (m < 1 || m > 12) return { date: null, error: `There is no month ${m}. Enter the date as ${format}.` };
  const days = new Date(y, m, 0).getDate();
  if (d < 1) return { date: null, error: `There is no day ${d}. Enter the date as ${format}.` };
  if (d > days) return { date: null, error: `${MONTH_NAMES[m - 1]} ${y} has only ${days} days.` };
  return { date: new Date(y, m - 1, d), error: "" };
}

/** Rounds `minutes` to a multiple of `step`. */
export function snap(minutes: number, step: number): number {
  return Math.round(minutes / step) * step;
}

/** The next half hour after `ms`. */
export function nextHalfHour(ms: number): number {
  const d = new Date(ms);
  d.setSeconds(0, 0);
  const m = d.getMinutes();
  d.setMinutes(m < 30 ? 30 : 60);
  return d.getTime();
}

/** "in 12m", "in 1h 5m", "now", "12m left" for the countdown texts. */
export function relative(start: number, end: number, now: number): string {
  if (start <= now && end > now) return `${formatDuration(Math.max(MINUTE, Math.ceil((end - now) / MINUTE) * MINUTE))} left`;
  const until = start - now;
  if (until < MINUTE) return "now";
  return `in ${formatDuration(Math.ceil(until / MINUTE) * MINUTE)}`;
}
