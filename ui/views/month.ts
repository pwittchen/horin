// Month view (SPEC.md §6.3): a 6-week grid of one-line chips, "+N more" for full cells.

import type { CalEvent, RangeView } from "../api";
import { el, eventClasses, state, titleNode, type Period } from "../state";
import { addDays, formatDay, formatTime, isWeekend, sameDay, weekdayShort } from "../time";
import { defaultColor, shiftDays, type GridHooks } from "./week";

const CHIP_HEIGHT = 20;
const CELL_HEAD = 26;
const DRAG_THRESHOLD = 4;

export class MonthView {
  readonly root = el("div", "month");
  private period!: Period;
  private range!: RangeView;
  private cells: HTMLElement[] = [];
  private popover: HTMLElement | null = null;

  constructor(private readonly hooks: GridHooks & { morePopover: (p: HTMLElement | null) => void }) {}

  render(period: Period, range: RangeView, anchor: Date): void {
    this.period = period;
    this.range = range;
    this.closePopover();
    const dows = el("div", "month-dows");
    const now = new Date(state.now);
    const inMonth = now.getMonth() === anchor.getMonth() && now.getFullYear() === anchor.getFullYear();
    for (let i = 0; i < 7; i++) {
      const d = addDays(period.first, i);
      dows.append(el("div", inMonth && d.getDay() === now.getDay() ? "today" : "", weekdayShort(d)));
    }
    const grid = el("div", "month-grid");
    const perDay = this.perDay();
    const today = new Date(state.now);
    this.cells = [];
    for (let i = 0; i < period.days; i++) {
      const day = addDays(period.first, i);
      const cell = el("div", "cell");
      cell.dataset.day = String(i);
      if (isWeekend(day)) cell.classList.add("weekend");
      if (day.getMonth() !== anchor.getMonth()) cell.classList.add("other");
      if (sameDay(day, today)) cell.classList.add("today");
      cell.append(el("span", "cell-num", String(day.getDate())));
      cell.addEventListener("dblclick", (e) => {
        if (!(e.target as HTMLElement).closest(".chip")) this.hooks.openDay(day);
      });
      grid.append(cell);
      this.cells.push(cell);
    }
    this.root.replaceChildren(dows, grid);
    // How many chips fit is read once, after the grid is in the document.
    requestAnimationFrame(() => {
      const height = this.cells[0]?.clientHeight ?? 100;
      const fit = Math.max(1, Math.floor((height - CELL_HEAD) / CHIP_HEIGHT));
      this.cells.forEach((cell, i) => {
        const list = perDay[i];
        const shown = list.length > fit ? fit - 1 : list.length;
        for (const e of list.slice(0, shown)) cell.append(chip(e));
        if (list.length > shown) {
          const more = el("button", "more", `+${list.length - shown} more`);
          more.type = "button";
          more.addEventListener("click", (ev) => {
            ev.stopPropagation();
            this.showDay(i, list, more);
          });
          cell.append(more);
        }
      });
    });
    this.pointer(grid);
  }

  /** Each day's events: all-day and multi-day first, then timed ones by start. */
  private perDay(): CalEvent[][] {
    const out: CalEvent[][] = Array.from({ length: this.period.days }, () => []);
    const bars = [...this.range.bars].sort((a, b) => a.row - b.row);
    for (const bar of bars) {
      const e = state.events.get(bar.id);
      if (!e) continue;
      for (let d = bar.start_day; d < bar.end_day && d < out.length; d++) out[d].push(e);
    }
    const timed = [...this.range.blocks].sort((a, b) => a.day - b.day || a.top_min - b.top_min);
    for (const b of timed) {
      const e = state.events.get(b.id);
      if (e && !out[b.day].includes(e)) out[b.day].push(e);
    }
    return out;
  }

  private showDay(i: number, list: CalEvent[], anchor: HTMLElement): void {
    this.closePopover();
    const pop = el("div", "popover");
    pop.append(el("h3", "", formatDay(addDays(this.period.first, i), true)));
    const items = el("div", "day-list");
    for (const e of list) items.append(chip(e));
    pop.append(items);
    document.body.append(pop);
    const r = anchor.getBoundingClientRect();
    const w = 260;
    pop.style.width = `${w}px`;
    pop.style.left = `${Math.max(8, Math.min(window.innerWidth - w - 8, r.left))}px`;
    pop.style.top = `${Math.max(8, Math.min(window.innerHeight - pop.offsetHeight - 8, r.top - 40))}px`;
    pop.addEventListener("click", (e) => {
      const c = (e.target as HTMLElement).closest<HTMLElement>(".chip");
      if (c?.dataset.id) this.hooks.select(c.dataset.id);
    });
    pop.addEventListener("contextmenu", (e) => {
      const c = (e.target as HTMLElement).closest<HTMLElement>(".chip");
      if (!c?.dataset.id) return;
      e.preventDefault();
      this.hooks.context(c.dataset.id);
    });
    this.popover = pop;
    this.hooks.morePopover(pop);
  }

  closePopover(): void {
    this.popover?.remove();
    if (this.popover) this.hooks.morePopover(null);
    this.popover = null;
  }

  private pointer(grid: HTMLElement): void {
    grid.addEventListener("contextmenu", (e) => {
      const c = (e.target as HTMLElement).closest<HTMLElement>(".chip");
      if (!c?.dataset.id) return;
      e.preventDefault();
      this.hooks.context(c.dataset.id);
    });
    grid.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      const target = e.target as HTMLElement;
      if (target.closest(".more")) return;
      const cellAt = (x: number, y: number) =>
        (document.elementFromPoint(x, y) as HTMLElement | null)?.closest<HTMLElement>(".cell");
      const c = target.closest<HTMLElement>(".chip");
      const cell = target.closest<HTMLElement>(".cell");
      if (!cell) return;
      if (c?.dataset.id) {
        const ev = state.events.get(c.dataset.id);
        if (!ev) return;
        e.preventDefault();
        let moved = false;
        let over: HTMLElement | null = cell;
        const move = (m: PointerEvent) => {
          if (!moved && Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) < DRAG_THRESHOLD) return;
          if (!ev.writable) return;
          moved = true;
          document.body.classList.add("dragging");
          const next = cellAt(m.clientX, m.clientY) ?? over;
          if (next !== over) {
            over?.classList.remove("drop-target");
            next?.classList.add("drop-target");
            over = next;
          }
        };
        const up = () => {
          window.removeEventListener("pointermove", move);
          window.removeEventListener("pointerup", up);
          document.body.classList.remove("dragging");
          over?.classList.remove("drop-target");
          if (!moved) {
            this.hooks.select(ev.id);
            return;
          }
          const days = Number(over?.dataset.day) - Number(cell.dataset.day);
          if (days) this.hooks.move(ev.id, shiftDays(ev.start, days), shiftDays(ev.end, days));
        };
        window.addEventListener("pointermove", move);
        window.addEventListener("pointerup", up);
        return;
      }
      if (this.hooks.dismissing()) {
        this.hooks.select(null);
        return;
      }
      const day = addDays(this.period.first, Number(cell.dataset.day));
      const ghost = el("div", "chip allday ghost");
      ghost.style.setProperty("--cal", defaultColor());
      ghost.append(el("span", "title", "New event"));
      cell.querySelector(".cell-num")!.after(ghost);
      this.hooks.create(day.getTime(), addDays(day, 1).getTime(), true, ghost);
    });
  }
}

export function chip(e: CalEvent): HTMLElement {
  const lane = e.all_day || e.end - e.start >= 24 * 3_600_000;
  const c = el("div", lane ? "chip allday" : "chip");
  c.classList.add(...eventClasses(e, state.now));
  c.dataset.id = e.id;
  c.style.setProperty("--cal", e.color);
  if (!lane) c.append(el("span", "time", formatTime(e.start, true)));
  c.append(titleNode(e));
  c.title = e.title;
  return c;
}
