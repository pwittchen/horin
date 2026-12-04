// The sidebar's mini month (SPEC.md §5.2): today filled, the shown range shaded, dots on days
// with events; clicking a day moves the main view there.

import { api } from "./api";
import { cacheKey, cached, el, remember, state } from "./state";
import { addDays, addMonths, isoDate, formatMonthYear, prefs, sameDay, startOfMonth, startOfWeek, weekdayNarrow, weekNumber } from "./time";
import { icons } from "./icons";

export class MiniMonth {
  private month = startOfMonth(new Date());
  private range: [number, number] = [0, 0];
  private seq = 0;

  constructor(
    private readonly root: HTMLElement,
    private readonly pick: (day: Date) => void,
  ) {}

  /** Shows the month of `anchor` and shades `[from, to)`. */
  follow(anchor: Date, from: Date, to: Date): void {
    this.month = startOfMonth(anchor);
    this.range = [from.getTime(), to.getTime()];
    this.render();
  }

  render(): void {
    const head = el("div", "mm-head");
    const prev = el("button", "icon-btn");
    prev.innerHTML = icons.chevronLeft;
    prev.title = "Previous month";
    prev.addEventListener("click", () => this.shift(-1));
    const next = el("button", "icon-btn");
    next.innerHTML = icons.chevronRight;
    next.title = "Next month";
    next.addEventListener("click", () => this.shift(1));
    head.append(el("span", "mm-title", formatMonthYear(this.month)), prev, next);

    const grid = el("div", "mm-grid");
    grid.classList.toggle("with-weeks", prefs.weekNumbers);
    const first = startOfWeek(this.month);
    if (prefs.weekNumbers) grid.append(el("div", "mm-wk"));
    for (let i = 0; i < 7; i++) grid.append(el("div", "mm-dow", weekdayNarrow(addDays(first, i))));
    const today = new Date(state.now);
    const days: HTMLElement[] = [];
    for (let i = 0; i < 42; i++) {
      const day = addDays(first, i);
      if (prefs.weekNumbers && i % 7 === 0) grid.append(el("div", "mm-wk", String(weekNumber(day))));
      const cell = el("div", "mm-cell");
      const t = day.getTime();
      const [from, to] = this.range;
      if (t >= from && t < to) {
        cell.classList.add("in-range");
        if (i % 7 === 0 || t === from) cell.classList.add("range-start");
        if (i % 7 === 6 || addDays(day, 1).getTime() >= to) cell.classList.add("range-end");
      }
      const b = el("button", "mm-day", String(day.getDate()));
      b.type = "button";
      if (day.getMonth() !== this.month.getMonth()) b.classList.add("other");
      if (sameDay(day, today)) b.classList.add("today");
      b.addEventListener("click", () => this.pick(day));
      cell.append(b);
      grid.append(cell);
      days.push(b);
    }
    this.root.replaceChildren(head, grid);
    void this.dots(first, days);
  }

  private shift(by: number): void {
    this.month = addMonths(this.month, by);
    this.render();
  }

  /** Marks the days that have events (from the range cache, or one fetch). */
  private async dots(first: Date, days: HTMLElement[]): Promise<void> {
    const seq = ++this.seq;
    const key = cacheKey(first, 42);
    let view = cached(key);
    if (!view) {
      try {
        view = await api.eventsInRange(isoDate(first), 42);
      } catch {
        return;
      }
      remember(key, view);
    }
    if (seq !== this.seq) return;
    const has = new Set<number>();
    for (const b of view.blocks) has.add(b.day);
    for (const bar of view.bars) for (let d = bar.start_day; d < bar.end_day; d++) has.add(d);
    has.forEach((d) => days[d]?.classList.add("has-events"));
  }
}

