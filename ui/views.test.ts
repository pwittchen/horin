import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import type { CalEvent, Config } from "./api";
import { cityName, dayHint, formatOffset, isDaytime, offsetFromLocal, searchZones, sortClocks, timeIn, validZone, zoneOf } from "./clocks";
import { changelogStartupAction, isNewerVersion, renderMarkdown } from "./about";
import { handleMenu, showMenu } from "./context";
import { alertLabel, initials } from "./details";
import { googleCalendarUrl } from "./google";
import { defaultAlerts, nextAlert } from "./alerts";
import { eventClasses, period, state, step, stepDay } from "./state";
import { isoDate, prefs, whenLines } from "./time";
import { updateStatusText } from "./settings";
import { shiftDays } from "./views/week";
import { heat } from "./views/year";

function event(over: Partial<CalEvent> = {}): CalEvent {
  return {
    id: "a@1",
    external_id: "x",
    title: "Standup",
    start: 0,
    end: 1,
    all_day: false,
    calendar_id: "c",
    calendar: "Work",
    color: "#ff0000",
    writable: true,
    location: "",
    url: "",
    notes: "",
    availability: "busy",
    status: "confirmed",
    my_status: null,
    organizer: null,
    attendees: [],
    i_organize: false,
    has_guests: false,
    recurring: false,
    repeat: null,
    repeat_summary: "",
    alarms: [],
    conference: null,
    time_zone: "",
    created: 0,
    ...over,
  };
}

describe("update status", () => {
  it("says when horin last checked and what it found", () => {
    prefs.hour12 = false;
    const now = new Date(2026, 11, 13, 16, 0).getTime();
    expect(updateStatusText(null, null, now)).toBe("Not checked yet");
    expect(updateStatusText(new Date(2026, 11, 13, 14, 5).getTime(), null, now)).toBe("Up to date · checked today at 14:05");
    expect(updateStatusText(new Date(2026, 11, 12, 9, 0).getTime(), "0.6.0", now)).toBe("horin 0.6.0 is available · checked yesterday at 09:00");
    expect(updateStatusText(new Date(2026, 11, 1, 9, 0).getTime(), null, now)).toMatch(/^Up to date · checked .+ at 09:00$/);
  });
});

describe("periods", () => {
  beforeEach(() => {
    prefs.firstDay = 1;
    state.cfg = { view: { show_weekends: true } } as unknown as Config;
    state.lead = null;
  });

  it("centers the week on a day", () => {
    state.cfg.view.week_layout = "centered";
    const thu = new Date(2026, 11, 3);
    const week = period("week", thu);
    expect(isoDate(week.first)).toBe("2026-11-30");
    expect(isoDate(period("week", new Date(2026, 11, 6)).first)).toBe("2026-12-03");
    // A day at a time keeps the day in the middle.
    expect(isoDate(period("week", stepDay(thu, 1)).first)).toBe("2026-12-01");
    expect(state.lead).toBeNull();
  });

  it("moves the calendar week by single days", () => {
    let d = new Date(2026, 11, 3);
    d = stepDay(d, 1);
    expect(isoDate(period("week", d).first)).toBe("2026-12-01");
    d = stepDay(d, 1);
    d = stepDay(d, 1);
    expect(isoDate(period("week", d).first)).toBe("2026-12-03");
    d = stepDay(d, -4);
    expect(isoDate(period("week", d).first)).toBe("2026-11-29");
    // A whole week from there keeps the same first weekday.
    expect(isoDate(period("week", step("week", d, 1)).first)).toBe("2026-12-06");
    // Today and going to a date clear the shift.
    state.lead = null;
    expect(isoDate(period("week", d).first)).toBe("2026-11-30");
  });

  it("covers a day, a week and six weeks", () => {
    const thu = new Date(2026, 11, 3);
    expect(period("day", thu)).toMatchObject({ days: 1, shown: [0] });
    const week = period("week", thu);
    expect(isoDate(week.first)).toBe("2026-11-30");
    expect(week.shown).toHaveLength(7);
    const month = period("month", thu);
    expect(isoDate(month.first)).toBe("2026-11-30");
    expect(month.days).toBe(42);
  });

  it("hides weekends in a 5-day week", () => {
    state.cfg.view.show_weekends = false;
    expect(period("week", new Date(2026, 11, 3)).shown).toEqual([0, 1, 2, 3, 4]);
  });

  it("steps by one period", () => {
    const d = new Date(2026, 11, 3);
    expect(isoDate(step("day", d, 1))).toBe("2026-12-04");
    expect(isoDate(step("week", d, -1))).toBe("2026-11-26");
    expect(isoDate(step("month", d, 1))).toBe("2027-01-01");
    expect(isoDate(step("year", d, -1))).toBe("2025-01-01");
  });

  it("covers a whole year, leap years too", () => {
    const y = period("year", new Date(2026, 6, 14));
    expect(isoDate(y.first)).toBe("2026-01-01");
    expect(y.days).toBe(365);
    expect(period("year", new Date(2028, 1, 1)).days).toBe(366);
  });

  it("shades busier days more in Year view", () => {
    expect([0, 1, 2, 3, 4, 5, 6, 20].map(heat)).toEqual([0, 1, 2, 2, 3, 3, 4, 4]);
  });
});

describe("event states", () => {
  it("maps the event to its classes", () => {
    state.selected = null;
    expect(eventClasses(event({ end: 10 }), 20)).toContain("past");
    expect(eventClasses(event({ my_status: "declined" }), 0)).toContain("declined");
    expect(eventClasses(event({ my_status: "pending" }), 0)).toContain("pending");
    expect(eventClasses(event({ my_status: "tentative" }), 0)).toContain("tentative");
    expect(eventClasses(event({ availability: "free" }), 0)).toContain("free");
    expect(eventClasses(event({ status: "cancelled" }), 0)).toContain("cancelled");
    expect(eventClasses(event({ writable: false }), 0)).toContain("readonly");
    state.selected = "a@1";
    expect(eventClasses(event(), 0)).toContain("selected");
  });

  it("keeps the wall-clock time when shifting days", () => {
    const start = new Date(2026, 2, 27, 9, 30).getTime();
    const moved = new Date(shiftDays(start, 3));
    expect([moved.getDate(), moved.getHours(), moved.getMinutes()]).toEqual([30, 9, 30]);
  });
});

describe("details helpers", () => {
  it("labels alerts", () => {
    expect(alertLabel(0)).toBe("At time of event");
    expect(alertLabel(10)).toBe("10 min before");
    expect(alertLabel(60)).toBe("1 h before");
    expect(alertLabel(1440)).toBe("1 day before");
    expect(alertLabel(2880)).toBe("2 days before");
    expect(alertLabel(10080)).toBe("1 week before");
    prefs.hour12 = false;
    expect(alertLabel(-540, true)).toBe("On the day at 09:00");
    expect(alertLabel(900, true)).toBe("1 day before at 09:00");
    expect(alertLabel(2340, true)).toBe("2 days before at 09:00");
    expect(alertLabel(9540, true)).toBe("1 week before at 09:00");
  });

  it("picks default and next alerts", () => {
    expect(defaultAlerts(10, false)).toEqual([10]);
    expect(defaultAlerts(10, true)).toEqual([-540]);
    expect(defaultAlerts(-1, false)).toEqual([]);
    expect(nextAlert([], false, 10)).toBe(10);
    expect(nextAlert([10], false, 10)).toBe(0);
    expect(nextAlert([0, 10], false, 10)).toBe(5);
    expect(nextAlert([-540], true, 10)).toBe(900);
  });

  it("makes initials", () => {
    expect(initials("Ada Lovelace")).toBe("AL");
    expect(initials("ada@example.com")).toBe("AD");
    expect(initials("john.ronald.tolkien@x.org")).toBe("JT");
    expect(initials("")).toBe("?");
  });
});

describe("changelog", () => {
  it("compares versions", () => {
    expect(isNewerVersion("1.2.0", "1.1.9")).toBe(true);
    expect(isNewerVersion("1.0.0", "1.0.0")).toBe(false);
    expect(changelogStartupAction(undefined, "1.0.0")).toBe("seed");
    expect(changelogStartupAction("1.0.0", "1.1.0")).toBe("show");
    expect(changelogStartupAction("1.1.0", "1.0.0")).toBe("seed");
    expect(changelogStartupAction("1.0.0", "1.0.0")).toBe("none");
  });

  it("renders release notes without HTML injection", () => {
    const root = renderMarkdown("## New\n- **Fast** `grid`\n- see [docs](https://x.y)\n\n<img src=x onerror=alert(1)>");
    expect(root.querySelector("h4")?.textContent).toBe("New");
    expect(root.querySelectorAll("li")).toHaveLength(2);
    expect(root.querySelector("strong")?.textContent).toBe("Fast");
    expect(root.querySelector("a")?.getAttribute("href")).toBe("https://x.y");
    expect(root.querySelector("img")).toBeNull();
  });
});

describe("context menu", () => {
  it("runs the picked item once", () => {
    const hit = vi.fn();
    showMenu([{ label: "One", action: hit }, null, { label: "Two", action: () => {} }]);
    expect(handleMenu("ctx:0")).toBe(true);
    expect(handleMenu("ctx:0")).toBe(true);
    expect(hit).toHaveBeenCalledTimes(1);
    expect(handleMenu("today")).toBe(false);
  });
});

describe("world clocks", () => {
  it("names cities and checks zones", () => {
    expect(cityName("America/Argentina/Buenos_Aires")).toBe("Buenos Aires");
    expect(cityName("UTC")).toBe("UTC");
    expect(validZone("Asia/Tokyo")).toBe(true);
    expect(validZone("Mars/Olympus")).toBe(false);
  });

  it("formats offsets", () => {
    expect(formatOffset(0)).toBe("Same time");
    expect(formatOffset(480)).toBe("+8h");
    expect(formatOffset(-330)).toBe("−5h 30m");
    expect(formatOffset(45)).toBe("+45m");
  });

  it("computes the time and offset in a zone", () => {
    const ms = Date.UTC(2026, 0, 15, 23, 30);
    prefs.hour12 = false;
    expect(timeIn(ms, "UTC")).toBe("23:30");
    expect(timeIn(ms, "Asia/Tokyo")).toBe("08:30");
    prefs.hour12 = true;
    expect(timeIn(ms, "Asia/Tokyo")).toBe("8:30 AM");
    prefs.hour12 = false;
    const local = -new Date(ms).getTimezoneOffset();
    expect(offsetFromLocal(ms, "UTC")).toBe(-local);
    expect(offsetFromLocal(ms, "Asia/Tokyo")).toBe(540 - local);
    expect(offsetFromLocal(ms, "Asia/Kolkata")).toBe(330 - local);
    expect(dayHint(ms, Intl.DateTimeFormat().resolvedOptions().timeZone)).toBe("");
  });

  it("sorts clocks: local time first, then earliest to latest", () => {
    const ms = Date.UTC(2026, 0, 15, 12, 0);
    const local = Intl.DateTimeFormat().resolvedOptions().timeZone;
    const sorted = sortClocks(["Asia/Tokyo", "America/New_York", local, "Pacific/Honolulu", "Asia/Kolkata"], ms);
    expect(sorted[0]).toBe(local);
    const offsets = sorted.slice(1).map((z) => offsetFromLocal(ms, z));
    expect(offsets).toEqual([...offsets].sort((a, b) => a - b));
    expect(sortClocks(["Munich=Europe/Berlin", "Europe/Berlin"], ms)).toEqual(["Europe/Berlin", "Munich=Europe/Berlin"]);
  });

  it("tells day from night", () => {
    expect(isDaytime(Date.UTC(2026, 0, 15, 12, 0), "UTC")).toBe(true);
    expect(isDaytime(Date.UTC(2026, 0, 15, 6, 0), "UTC")).toBe(true);
    expect(isDaytime(Date.UTC(2026, 0, 15, 17, 59), "UTC")).toBe(true);
    expect(isDaytime(Date.UTC(2026, 0, 15, 18, 0), "UTC")).toBe(false);
    expect(isDaytime(Date.UTC(2026, 0, 15, 23, 30), "Asia/Tokyo")).toBe(true);
    expect(isDaytime(Date.UTC(2026, 0, 15, 12, 0), "San Francisco=America/Los_Angeles")).toBe(false);
  });

  it("searches zones by city first", () => {
    expect(searchZones("tokyo")).toEqual(["Asia/Tokyo"]);
    expect(cityName(searchZones("buenos")[0])).toBe("Buenos Aires");
    expect(searchZones("new york")).toContain("America/New_York");
    expect(searchZones("tokyo", ["Asia/Tokyo"])).toEqual([]);
    expect(searchZones("  ")).toEqual([]);
  });

  it("finds cities without their own zone", () => {
    const sf = "San Francisco=America/Los_Angeles";
    expect(searchZones("san fran")).toEqual([sf]);
    expect(cityName(sf)).toBe("San Francisco");
    expect(zoneOf(sf)).toBe("America/Los_Angeles");
    expect(validZone(sf)).toBe(true);
    expect(validZone("Nowhere=")).toBe(false);
    const ms = Date.UTC(2026, 0, 15, 23, 30);
    expect(timeIn(ms, sf)).toBe(timeIn(ms, "America/Los_Angeles"));
    expect(searchZones("krakow")).toContain("Kraków=Europe/Warsaw");
    expect(searchZones("san francisco", [sf])).toEqual([]);
  });
});

describe("when lines", () => {
  it("puts the hours under the dates", () => {
    prefs.hour12 = false;
    const s = new Date(2026, 11, 1, 11, 0).getTime();
    const [d, h] = whenLines({ start: s, end: s + 30 * 60_000, all_day: false });
    expect(d).not.toContain("11:00");
    expect(h).toBe("11:00 – 11:30 (30m)");
    const day = new Date(2026, 11, 1).getTime();
    expect(whenLines({ start: day, end: day + 86_400_000, all_day: true })[1]).toBe("All day");
  });
});

describe("google calendar links", () => {
  const google = { id: "g", title: "me@gmail.com", kind: "caldav", calendars: [] };
  it("links an event created in Google to its page", () => {
    const e = event({ external_id: "abc123@google.com", recurring: false });
    const url = googleCalendarUrl(e, google, "me@gmail.com")!;
    expect(url).toBe(`https://calendar.google.com/calendar/event?eid=${btoa("abc123 me@gmail.com").replace(/=+$/, "")}&authuser=me%40gmail.com`);
  });
  it("adds the instance to a recurring event's id", () => {
    const start = Date.UTC(2026, 11, 4, 9, 30);
    const e = event({ external_id: "abc@google.com", recurring: true, start, end: start + 1_800_000 });
    const eid = new URL(googleCalendarUrl(e, google, "me@gmail.com")!).searchParams.get("eid")!;
    expect(atob(eid)).toBe("abc_20261204T093000Z me@gmail.com");
  });
  it("falls back to the day for other events and secondary calendars", () => {
    const start = new Date(2026, 11, 4, 10).getTime();
    const e = event({ external_id: "x@outlook.com", start, end: start + 3_600_000 });
    expect(googleCalendarUrl(e, google, "me@gmail.com")).toBe("https://calendar.google.com/calendar/r/day/2026/12/4?authuser=me%40gmail.com");
    const g = event({ external_id: "abc@google.com", start, end: start + 3_600_000 });
    expect(googleCalendarUrl(g, google, "Team")).toContain("/r/day/2026/12/4");
  });
  it("is null for other accounts", () => {
    const icloud = { id: "i", title: "iCloud", kind: "icloud", calendars: [] };
    expect(googleCalendarUrl(event({ external_id: "abc@google.com" }), icloud, "Home")).toBeNull();
    expect(googleCalendarUrl(event({ external_id: "x" }), { ...google, title: "work@fastmail.com" }, "Work")).toBeNull();
  });
});
