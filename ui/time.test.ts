import { describe, expect, it } from "vitest";
import {
  addDays,
  addMonths,
  dateInput,
  datePlaceholder,
  formatDate,
  formatDay,
  formatDuration,
  formatWhen,
  isoDate,
  nextHalfHour,
  parseDate,
  parseTime,
  periodTitle,
  readDateField,
  localeFirstDay,
  prefs,
  setLocale,
  relative,
  upcomingGroup,
  snap,
  startOfWeek,
  weekNumber,
} from "./time";

describe("parseTime", () => {
  it.each([
    ["9", 540],
    ["930", 570],
    ["9:30", 570],
    ["9:30p", 1290],
    ["9:30 pm", 1290],
    ["14", 840],
    ["2pm", 840],
    ["12a", 0],
    ["12p", 720],
    ["0", 0],
    ["24", 1440],
  ])("%s → %i", (text, minutes) => {
    expect(parseTime(text)).toBe(minutes);
  });

  it.each(["", "abc", "25", "9:75", "13pm", "0am"])("rejects %s", (text) => {
    expect(parseTime(text)).toBeNull();
  });
});

describe("parseDate", () => {
  const today = new Date(2026, 11, 3); // Thu, Dec 3 2026

  it("parses relative and named dates", () => {
    expect(isoDate(parseDate("today", today)!)).toBe("2026-12-03");
    expect(isoDate(parseDate("tomorrow", today)!)).toBe("2026-12-04");
    expect(isoDate(parseDate("+3d", today)!)).toBe("2026-12-06");
    expect(isoDate(parseDate("-2w", today)!)).toBe("2026-11-19");
    expect(isoDate(parseDate("+1m", today)!)).toBe("2027-01-03");
    expect(isoDate(parseDate("2026-12-24", today)!)).toBe("2026-12-24");
    expect(isoDate(parseDate("dec 24", today)!)).toBe("2026-12-24");
    expect(isoDate(parseDate("24 December", today)!)).toBe("2026-12-24");
    expect(isoDate(parseDate("jan 5", today)!)).toBe("2027-01-05");
    expect(isoDate(parseDate("mar 1 2025", today)!)).toBe("2025-03-01");
  });

  it("parses weekdays", () => {
    expect(isoDate(parseDate("mon", today)!)).toBe("2026-12-07");
    expect(isoDate(parseDate("next mon", today)!)).toBe("2026-12-07");
    expect(isoDate(parseDate("thu", today)!)).toBe("2026-12-03");
    expect(isoDate(parseDate("next thu", today)!)).toBe("2026-12-10");
    expect(isoDate(parseDate("last fri", today)!)).toBe("2026-11-27");
  });

  it("rejects nonsense", () => {
    expect(parseDate("", today)).toBeNull();
    expect(parseDate("hello", today)).toBeNull();
    expect(parseDate("feb 31", today)).toBeNull();
  });
});

describe("week math", () => {
  it("starts weeks on the configured day", () => {
    const thu = new Date(2026, 11, 3);
    expect(isoDate(startOfWeek(thu, 1))).toBe("2026-11-30");
    expect(isoDate(startOfWeek(thu, 0))).toBe("2026-11-29");
    expect(isoDate(startOfWeek(thu, 6))).toBe("2026-11-28");
  });

  it("adds days and months", () => {
    expect(isoDate(addDays(new Date(2026, 11, 31), 1))).toBe("2027-01-01");
    expect(isoDate(addMonths(new Date(2026, 0, 31), 1))).toBe("2026-02-28");
  });

  it("numbers ISO weeks", () => {
    expect(weekNumber(new Date(2026, 0, 1))).toBe(1);
    expect(weekNumber(new Date(2026, 11, 31))).toBe(53);
  });
});

describe("date format", () => {
  const day = new Date(2026, 11, 4);
  const cases = [
    ["YYYY-MM-DD", "2026-12-04", "2026-12-04"],
    ["DD.MM.YYYY", "04.12.2026", "04.12."],
    ["DD/MM/YYYY", "04/12/2026", "04/12"],
    ["MM/DD/YYYY", "12/04/2026", "12/04"],
    ["D MMM YYYY", "4 Dec 2026", "4 Dec"],
    ["MMM D, YYYY", "Dec 4, 2026", "Dec 4"],
  ] as const;

  it.each(cases)("%s writes, shortens and reads back", (format, full, short) => {
    prefs.dateFormat = format;
    try {
      expect(formatDate(day)).toBe(full);
      expect(dateInput(day)).toBe(full);
      expect(datePlaceholder()).toBe(format);
      expect(formatDay(day, true)).toMatch(new RegExp(`^\\S+, ${full.replace(/\./g, "\\.")}$`));
      expect(formatDay(day)).toMatch(new RegExp(`^\\S+, ${short.replace(/\./g, "\\.")}$`));
      expect(isoDate(parseDate(dateInput(day), day)!)).toBe("2026-12-04");
      expect(isoDate(parseDate(short, day)!)).toBe("2026-12-04");
      expect(formatWhen({ start: day.getTime(), end: addDays(day, 1).getTime(), all_day: true })).toContain(short);
    } finally {
      prefs.dateFormat = "system";
    }
  });

  it("orders day and month by the format", () => {
    const today = new Date(2026, 0, 1);
    try {
      prefs.dateFormat = "DD/MM/YYYY";
      expect(isoDate(parseDate("1/2/2026", today)!)).toBe("2026-02-01");
      prefs.dateFormat = "MM/DD/YYYY";
      expect(isoDate(parseDate("1/2/2026", today)!)).toBe("2026-01-02");
    } finally {
      prefs.dateFormat = "system";
    }
  });

  it("reads a date field only in the active format", () => {
    const today = new Date(2026, 11, 4);
    const read = (text: string) => readDateField(text, today);
    try {
      prefs.dateFormat = "DD.MM.YYYY";
      expect(isoDate(read("24.12.2026").date!)).toBe("2026-12-24");
      expect(isoDate(read(" 4.1.2027 ").date!)).toBe("2027-01-04");
      expect(isoDate(read("tomorrow").date!)).toBe("2026-12-05");
      expect(isoDate(read("+3d").date!)).toBe("2026-12-07");
      for (const other of ["2026-12-24", "24/12/2026", "12/24/2026", "dec 24", "24 Dec 2026", "24.12.", "24.12.26", "dec", "hello"]) {
        expect(read(other)).toEqual({ date: null, error: "Enter the date as DD.MM.YYYY, e.g. 31.12.2026." });
      }
      expect(read("24.13.2026").error).toBe("There is no month 13. Enter the date as DD.MM.YYYY.");
      expect(read("31.02.2026").error).toBe("Feb 2026 has only 28 days.");
      expect(read("00.02.2026").error).toBe("There is no day 0. Enter the date as DD.MM.YYYY.");
      expect(read("").error).toBe("Enter a date.");

      prefs.dateFormat = "MM/DD/YYYY";
      expect(isoDate(read("12/24/2026").date!)).toBe("2026-12-24");
      expect(read("24/12/2026").error).toBe("There is no month 24. Enter the date as MM/DD/YYYY.");
      expect(read("12.24.2026").error).toContain("Enter the date as MM/DD/YYYY");

      prefs.dateFormat = "D MMM YYYY";
      expect(isoDate(read("24 Dec 2026").date!)).toBe("2026-12-24");
      expect(isoDate(read("24 december 2026").date!)).toBe("2026-12-24");
      expect(read("Dec 24, 2026").error).toContain("Enter the date as D MMM YYYY");
      expect(read("24 Foo 2026").error).toBe("“foo” isn't a month. Enter the date as D MMM YYYY.");

      prefs.dateFormat = "MMM D, YYYY";
      expect(isoDate(read("Dec 24, 2026").date!)).toBe("2026-12-24");
      expect(read("Feb 30, 2028").error).toBe("Feb 2028 has only 29 days.");

      prefs.dateFormat = "system";
      expect(isoDate(read("2026-12-24").date!)).toBe("2026-12-24");
      expect(read("24.12.2026").error).toBe("Enter the date as YYYY-MM-DD, e.g. 2026-12-31.");
    } finally {
      prefs.dateFormat = "system";
    }
  });

  it("keeps the system format in ISO fields", () => {
    expect(dateInput(day)).toBe("2026-12-04");
    expect(datePlaceholder()).toBe("YYYY-MM-DD");
    expect(formatDay(day)).not.toContain("2026");
  });
});

describe("formatting", () => {
  it("formats durations and period titles", () => {
    expect(formatDuration(60 * 60_000)).toBe("1h");
    expect(formatDuration(90 * 60_000)).toBe("1h 30m");
    expect(formatDuration(25 * 60_000)).toBe("25m");
    expect(periodTitle(new Date(2026, 10, 30), new Date(2026, 11, 6))).toMatch(/– .* 2026$/);
  });

  it("counts down", () => {
    const now = 1_000_000_000_000;
    expect(relative(now + 12 * 60_000, now + 60 * 60_000, now)).toBe("in 12m");
    expect(relative(now + 30_000, now + 60 * 60_000, now)).toBe("now");
    expect(relative(now - 60_000, now + 65 * 60_000, now)).toBe("1h 5m left");
  });

  it("snaps and rounds", () => {
    expect(snap(52, 15)).toBe(45);
    expect(snap(53, 15)).toBe(60);
    const d = new Date(2026, 11, 3, 9, 10);
    expect(new Date(nextHalfHour(d.getTime())).getMinutes()).toBe(30);
    prefs.hour12 = false;
  });
});

describe("upcoming groups", () => {
  const at = (d: number, h = 12, m = 0, mo = 11, y = 2026) => new Date(y, mo, d, h, m).getTime();

  it("groups from a Wednesday, weeks starting Monday", () => {
    prefs.firstDay = 1;
    const now = at(2, 10); // Wed, Dec 2
    const g = (start: number) => upcomingGroup(start, now);
    expect(g(at(2, 9))).toBe("Today"); // already under way
    expect(g(at(2, 23, 59))).toBe("Today");
    expect(g(at(3, 0))).toBe("Tomorrow");
    expect(g(at(4))).toBe("Later this week");
    expect(g(at(5))).toBe("This weekend");
    expect(g(at(6, 23))).toBe("This weekend");
    expect(g(at(7, 0))).toBe("Next week");
    expect(g(at(13))).toBe("Next week");
    expect(g(at(14))).toBe("Later this month");
    expect(g(at(31))).toBe("Later this month");
    expect(g(at(2, 12, 0, 0, 2027))).toBe("Later");
  });

  it("follows the first day of the week", () => {
    prefs.firstDay = 0;
    const g = (start: number) => upcomingGroup(start, at(2, 10));
    expect(g(at(6))).toBe("This weekend");
    expect(g(at(12))).toBe("Next week");
    expect(g(at(13))).toBe("Later this month");
    prefs.firstDay = 1;
  });

  it("treats the weekend as under way on Saturday and Sunday", () => {
    prefs.firstDay = 1;
    expect(upcomingGroup(at(6), at(5, 10))).toBe("Tomorrow");
    expect(upcomingGroup(at(7), at(5, 10))).toBe("Next week");
    expect(upcomingGroup(at(8), at(6, 10))).toBe("Next week");
    expect(upcomingGroup(at(12), at(6, 10))).toBe("Next week");
  });
});

describe("the Mac's locale", () => {
  it("writes system-format dates the Mac's way and picks its first weekday", () => {
    const day = new Date(2026, 11, 24);
    try {
      setLocale("de-DE");
      const german = new Intl.DateTimeFormat("de-DE", { month: "short", day: "numeric", year: "numeric" }).format(day);
      expect(formatDate(day)).toBe(german);
      expect(localeFirstDay()).toBe(1);
      setLocale("en-US");
      expect(formatDate(day)).toBe("Dec 24, 2026");
      expect(localeFirstDay()).toBe(0);
      // A tag that isn't one falls back to the web view's language.
      setLocale("not a locale!");
      expect(() => formatDate(day)).not.toThrow();
    } finally {
      setLocale(null);
    }
  });
});
