// Year view (SPEC.md §6.3): twelve small months, today filled, days shaded by how many events
// they have. A click lists the day's events; a double-click opens the day, a month's name the month.

import { api, type CalEvent } from "../api";
import { el, state } from "../state";
import { addDays, formatDay, isoDate, monthLong, prefs, sameDay, startOfWeek, weekdayNarrow, weekNumber } from "../time";
import { chip } from "./month";
import type { GridHooks } from "./week";

export interface YearHooks extends GridHooks {
  openMonth: (month: Date) => void;
  morePopover: (p: HTMLElement | null) => void;
}

/** Heat level 0–4 for a day with `n` events. */
export function heat(n: number): number {
  if (n <= 0) return 0;
  if (n <= 1) return 1;
  if (n <= 3) return 2;
  if (n <= 5) return 3;
  return 4;
}

export class YearView {
  readonly root = el("div", "year");
  private popover: HTMLElement | null = null;
  private seq = 0;

  constructor(private readonly hooks: YearHooks) {
    this.root.addEventListener("contextmenu", (e) => {
      const c = (e.target as HTMLElement).closest<HTMLElement>(".chip");
      if (!c?.dataset.id) return;
      e.preventDefault();
      this.hooks.context(c.dataset.id);
    });
  }

  /** Draws `year`; `counts[i]` is the number of events on day `i` from January 1. */
  render(year: number, counts: number[]): void {
    this.closePopover();
    const grid = el("div", "year-grid");
    const today = new Date(state.now);
    const jan1 = new Date(year, 0, 1);
    for (let m = 0; m < 12; m++) {
      const month = new Date(year, m, 1);
      const box = el("section", "ym");
      const title = el("button", "ym-title", monthLong(month));
      title.type = "button";
      if (today.getFullYear() === year && today.getMonth() === m) title.classList.add("current");
      title.addEventListener("click", () => this.hooks.openMonth(month));
      const days = el("div", "ym-grid");
      days.classList.toggle("with-weeks", prefs.weekNumbers);
      const first = startOfWeek(month);
      if (prefs.weekNumbers) days.append(el("div", "ym-wk"));
      for (let i = 0; i < 7; i++) days.append(el("div", "ym-dow", weekdayNarrow(addDays(first, i))));
      for (let i = 0; i < 42; i++) {
        const day = addDays(first, i);
        if (i % 7 === 0) {
          // A week entirely in the next month adds nothing.
          if (i > 0 && day.getMonth() !== m) break;
          if (prefs.weekNumbers) days.append(el("div", "ym-wk", String(weekNumber(day))));
        }
        if (day.getMonth() !== m) {
          days.append(el("div", "ym-cell"));
          continue;
        }
        const index = Math.round((day.getTime() - jan1.getTime()) / 86_400_000);
        const n = counts[index] ?? 0;
        const cell = el("div", "ym-cell");
        const b = el("button", "ym-day", String(day.getDate()));
        b.type = "button";
        const level = heat(n);
        if (level) b.dataset.heat = String(level);
        if (day.getDay() === 0 || day.getDay() === 6) b.classList.add("weekend");
        if (sameDay(day, today)) b.classList.add("today");
        b.title = n ? `${formatDay(day, true)} · ${n} ${n === 1 ? "event" : "events"}` : formatDay(day, true);
        b.addEventListener("click", () => {
          if (n) void this.showDay(day, b);
          else this.closePopover();
        });
        b.addEventListener("dblclick", () => this.hooks.openDay(day));
        cell.append(b);
        days.append(cell);
      }
      box.append(title, days);
      grid.append(box);
    }
    this.root.replaceChildren(grid);
  }

  /** Lists the events of `day` in a popover next to it. */
  private async showDay(day: Date, anchor: HTMLElement): Promise<void> {
    const seq = ++this.seq;
    let events: CalEvent[];
    try {
      const range = await api.eventsInRange(isoDate(day), 1);
      events = sortForDay(range.events);
    } catch {
      return;
    }
    if (seq !== this.seq || !anchor.isConnected) return;
    this.closePopover();
    for (const e of events) state.events.set(e.id, e);
    const pop = el("div", "popover");
    pop.append(el("h3", "", formatDay(day, true)));
    const items = el("div", "day-list");
    for (const e of events) items.append(chip(e));
    pop.append(items);
    pop.addEventListener("click", (e) => {
      const c = (e.target as HTMLElement).closest<HTMLElement>(".chip");
      if (c?.dataset.id) this.hooks.select(c.dataset.id);
    });
    pop.addEventListener("dblclick", () => this.hooks.openDay(day));
    pop.addEventListener("contextmenu", (e) => {
      const c = (e.target as HTMLElement).closest<HTMLElement>(".chip");
      if (!c?.dataset.id) return;
      e.preventDefault();
      this.hooks.context(c.dataset.id);
    });
    document.body.append(pop);
    const r = anchor.getBoundingClientRect();
    const w = 260;
    pop.style.width = `${w}px`;
    const right = r.right + 8;
    pop.style.left = `${right + w + 8 <= window.innerWidth ? right : Math.max(8, r.left - w - 8)}px`;
    pop.style.top = `${Math.max(8, Math.min(window.innerHeight - pop.offsetHeight - 8, r.top - 12))}px`;
    anchor.classList.add("open");
    this.popover = pop;
    this.hooks.morePopover(pop);
  }

  closePopover(): void {
    this.seq++;
    this.root.querySelector(".ym-day.open")?.classList.remove("open");
    this.popover?.remove();
    if (this.popover) this.hooks.morePopover(null);
    this.popover = null;
  }
}

/** All-day and multi-day events first, then timed ones by start. */
function sortForDay(events: CalEvent[]): CalEvent[] {
  const lane = (e: CalEvent) => e.all_day || e.end - e.start >= 86_400_000;
  return [...events].sort((a, b) => Number(lane(b)) - Number(lane(a)) || a.start - b.start);
}
