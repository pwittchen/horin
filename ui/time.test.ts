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
