import { describe, expect, it } from "vitest";
import {
  addDays,
  addMonths,
  formatDuration,
  isoDate,
  nextHalfHour,
  parseDate,
  parseTime,
  periodTitle,
  prefs,
  relative,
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
