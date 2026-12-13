// The main window's state: config, the shown period, calendars, the selection and a range cache.

import type { Account, CalEvent, Calendar, Config, RangeView, View } from "./api";
import { addDays, addMonths, isoDate, prefs, startOfDay, startOfMonth, startOfWeek } from "./time";

export const state = {
  cfg: null as unknown as Config,
  view: "week" as View,
  /** A day inside the shown period. */
  anchor: startOfDay(new Date()),
  /** Days from the Week view's first day to `anchor`, once it was moved by single days;
   *  null: the week starts where `[view] week_layout` puts it. */
  lead: null as number | null,
  now: Date.now(),
  accounts: [] as Account[],
  calendars: new Map<string, Calendar>(),
  selected: null as string | null,
  /** Events of the shown range, by id. */
  events: new Map<string, CalEvent>(),
  version: "",
  timeZone: "",
};

export interface Period {
  first: Date;
  days: number;
  /** The days in the period that are shown (Week view without weekends hides two). */
  shown: number[];
}

/** The period the view shows around `anchor`. */
export function period(view: View, anchor: Date): Period {
  switch (view) {
    case "day":
      return { first: startOfDay(anchor), days: 1, shown: [0] };
    case "week": {
      const first = weekFirst(anchor);
      const shown = [...Array(7).keys()].filter((i) => {
        if (state.cfg?.view.show_weekends !== false) return true;
        const d = addDays(first, i).getDay();
        return d !== 0 && d !== 6;
      });
      return { first, days: 7, shown };
    }
    case "month": {
      const first = startOfWeek(startOfMonth(anchor));
      const shown = [...Array(42).keys()];
      return { first, days: 42, shown };
    }
    case "year": {
      const first = new Date(anchor.getFullYear(), 0, 1);
      const days = Math.round((new Date(anchor.getFullYear() + 1, 0, 1).getTime() - first.getTime()) / 86_400_000);
      return { first, days, shown: [...Array(days).keys()] };
    }
  }
}

/** The first of the seven days Week view shows around `anchor`. */
function weekFirst(anchor: Date): Date {
  if (state.cfg?.view.week_layout === "centered") return addDays(startOfDay(anchor), -3);
  if (state.lead !== null) return addDays(startOfDay(anchor), -state.lead);
  return startOfWeek(anchor);
}

/** Moves `anchor` by single days in Week view. The week then starts on whatever day that
 *  leaves first, until `state.lead` is cleared (Today, or going to a date). */
export function stepDay(anchor: Date, by: number): Date {
  if (state.cfg?.view.week_layout !== "centered") {
    state.lead = Math.round((startOfDay(anchor).getTime() - weekFirst(anchor).getTime()) / 86_400_000);
  }
  return addDays(anchor, by);
}

/** Moves `anchor` by one period. */
export function step(view: View, anchor: Date, by: number): Date {
  switch (view) {
    case "day":
      return addDays(anchor, by);
    case "week":
      return addDays(anchor, 7 * by);
    case "month":
      return addMonths(startOfMonth(anchor), by);
    case "year":
      return new Date(anchor.getFullYear() + by, 0, 1);
  }
}

/** Ranges fetched from the core, newest last; dropped on any calendar change. */
const cache = new Map<string, RangeView>();
/** Year view's events per day, by year; dropped with the range cache. */
const yearCache = new Map<number, number[]>();
const CACHE_SIZE = 12;

export function cacheKey(first: Date, days: number): string {
  return `${isoDate(first)}:${days}:${prefs.firstDay}`;
}

export function cached(key: string): RangeView | undefined {
  const hit = cache.get(key);
  if (hit) {
    cache.delete(key);
    cache.set(key, hit);
  }
  return hit;
}

export function remember(key: string, view: RangeView): void {
  cache.set(key, view);
  while (cache.size > CACHE_SIZE) cache.delete(cache.keys().next().value!);
}

export function clearCache(): void {
  cache.clear();
  yearCache.clear();
}

export function cachedYear(year: number): number[] | undefined {
  return yearCache.get(year);
}

export function rememberYear(year: number, counts: number[]): void {
  yearCache.set(year, counts);
  while (yearCache.size > 4) yearCache.delete(yearCache.keys().next().value!);
}

/** Writable calendars, for the calendar pickers. */
export function writableCalendars(): Calendar[] {
  return state.accounts.flatMap((a) => a.calendars.filter((c) => c.writable && !c.excluded));
}

/** Text fields take keys; single-letter shortcuts are off while one is focused. */
export function typing(target: EventTarget | null = document.activeElement): boolean {
  const el = target as HTMLElement | null;
  if (!el) return false;
  return el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable;
}

/** CSS classes for an event's state (SPEC.md §6.4). */
export function eventClasses(e: CalEvent, now: number): string[] {
  const out: string[] = [];
  if (e.end <= now) out.push("past");
  if (e.my_status === "declined") out.push("declined");
  else if (e.my_status === "pending") out.push("pending");
  else if (e.my_status === "tentative" || e.status === "tentative") out.push("tentative");
  if (e.availability === "free") out.push("free");
  if (e.status === "cancelled") out.push("cancelled");
  if (!e.writable) out.push("readonly");
  if (e.id === state.selected) out.push("selected");
  return out;
}

/** The event's title element, with a muted "(No title)" for an empty one. */
export function titleNode(e: CalEvent): HTMLElement {
  const span = document.createElement("span");
  span.className = "title";
  if (e.title.trim()) span.textContent = e.title;
  else {
    const muted = document.createElement("span");
    muted.className = "untitled";
    muted.textContent = "(No title)";
    span.append(muted);
  }
  return span;
}

/** Shorthand for creating an element with a class and text. */
export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}
