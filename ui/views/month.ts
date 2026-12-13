// Month view (SPEC.md §6.3): a 6-week grid of one-line chips, multi-day events as one bar
// across the days of each week, "+N more" for full cells.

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
      for (let w = 0; w * 7 < this.cells.length; w++) this.layWeek(grid, w, fit, perDay);
    });
    this.pointer(grid);
  }

  /**
   * One week row: all-day and multi-day events become bars across the days they cover, each
   * in a slot (line) of its own for the whole week; timed events follow as chips in each cell.
   */
  private layWeek(grid: HTMLElement, w: number, fit: number, perDay: CalEvent[][]): void {
    const from = w * 7;
    const to = Math.min(from + 7, this.cells.length);
    const segs = this.range.bars
      .filter((b) => b.start_day < to && b.end_day > from && state.events.has(b.id))
      .map((b) => ({ e: state.events.get(b.id)!, s: Math.max(b.start_day, from), t: Math.min(b.end_day, to), row: b.row }))
      .sort((a, b) => a.s - b.s || b.t - b.s - (a.t - a.s) || a.row - b.row);
    // Slots: each bar takes the first line free for all its days this week.
    const slotEnd: number[] = [];
    const slots = new Map<(typeof segs)[number], number>();
    const daySlots: ((typeof segs)[number] | null)[][] = Array.from({ length: to - from }, () => []);
    for (const seg of segs) {
      let slot = slotEnd.findIndex((end) => end <= seg.s);
      if (slot < 0) slot = slotEnd.length;
      slotEnd[slot] = seg.t;
      slots.set(seg, slot);
      for (let d = seg.s; d < seg.t; d++) daySlots[d - from][slot] = seg;
    }
    // Per day: how many slot lines are shown, then the timed chips and "+N more".
    const shownSlots: number[] = [];
    for (let d = from; d < to; d++) {
      const cell = this.cells[d];
      const lines = Array.from(daySlots[d - from], (x) => x ?? null);
      const timed = perDay[d].filter((e) => !lines.some((x) => x?.e === e));
      const entries = lines.length + timed.length;
      const shown = entries > fit ? fit - 1 : entries;
      const slotsShown = Math.min(lines.length, shown);
      shownSlots.push(slotsShown);
      for (let i = 0; i < slotsShown; i++) cell.append(el("div", "slot"));
      for (const e of timed.slice(0, shown - slotsShown)) cell.append(chip(e));
      const hidden = lines.slice(slotsShown).filter(Boolean).length + Math.max(0, timed.length - (shown - slotsShown));
      if (hidden > 0) {
        const more = el("button", "more", `+${hidden} more`);
        more.type = "button";
        more.addEventListener("click", (ev) => {
          ev.stopPropagation();
          this.showDay(d, perDay[d], more);
        });
        cell.append(more);
      }
    }
    // The bars, split where a day has no room left for their slot.
    const rows = Math.ceil(this.cells.length / 7);
    for (const seg of segs) {
      const slot = slots.get(seg)!;
      let d = seg.s;
      while (d < seg.t) {
        if (shownSlots[d - from] <= slot) {
          d++;
          continue;
        }
        const start = d;
        while (d < seg.t && shownSlots[d - from] > slot) d++;
        const spacer = this.cells[start].querySelectorAll<HTMLElement>(".slot")[slot];
        const bar = chip(seg.e);
        bar.classList.add("month-bar");
        const first = addDays(this.period.first, start);
        const last = addDays(this.period.first, d - 1);
        const before = !sameDay(first, new Date(seg.e.start));
        const after = !sameDay(last, new Date(Math.max(seg.e.start, seg.e.end - 1)));
        bar.classList.toggle("cont-before", before);
        bar.classList.toggle("cont-after", after);
        const inL = before ? 1 : 5;
        const inR = after ? 0 : 4;
        const col = start - from;
        bar.style.left = `calc(${col} * 100% / 7 + ${inL}px)`;
        bar.style.width = `calc(${d - start} * 100% / 7 - ${inL + inR}px)`;
        bar.style.top = `calc(${w} * 100% / ${rows} + ${spacer.offsetTop}px)`;
        grid.append(bar);
      }
    }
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
      // By coordinates: multi-day bars lie over the cells, not inside them.
      const cellAt = (x: number, y: number) =>
        this.cells.find((c) => {
          const r = c.getBoundingClientRect();
          return x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        });
      const c = target.closest<HTMLElement>(".chip");
      const cell = target.closest<HTMLElement>(".cell") ?? cellAt(e.clientX, e.clientY);
      if (!cell) return;
      if (c?.dataset.id) {
        const ev = state.events.get(c.dataset.id);
        if (!ev) return;
        e.preventDefault();
        let moved = false;
        let over: HTMLElement | null = cell;
        // The event as it will sit on the day it is dragged to.
        let preview: HTMLElement | null = null;
        const source = [...grid.querySelectorAll<HTMLElement>(".chip[data-id]")].filter((n) => n.dataset.id === ev.id);
        const place = (target: HTMLElement | null) => {
          preview?.remove();
          preview = null;
          const away = !!target && target !== cell;
          for (const n of source) n.classList.toggle("drag-source", away);
          if (!away) return;
          preview = chip(ev);
          preview.classList.add("drag-preview");
          delete preview.dataset.id;
          // Below the day's bar lines, so it doesn't sit under a bar.
          const slots = target.querySelectorAll(".slot");
          (slots[slots.length - 1] ?? target.querySelector(".cell-num")!).after(preview);
        };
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
            place(over);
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
          // The preview stays until the move is saved and the month drawn again.
          if (days) this.hooks.move(ev.id, shiftDays(ev.start, days), shiftDays(ev.end, days));
          else place(null);
        };
        window.addEventListener("pointermove", move);
        window.addEventListener("pointerup", up);
        return;
      }
      if (this.hooks.dismissing()) {
        this.hooks.select(null);
        return;
      }
      e.preventDefault();
      const day = addDays(this.period.first, Number(cell.dataset.day));
      const ghost = el("div", "chip allday ghost");
      ghost.style.setProperty("--cal", defaultColor());
      ghost.append(el("span", "title", "New event"));
      // Below the day's bar lines, so the ghost doesn't sit under a bar.
      const slots = cell.querySelectorAll(".slot");
      (slots[slots.length - 1] ?? cell.querySelector(".cell-num")!).after(ghost);
      // On release: opened while the button is down, the sheet loses its title's focus to the click.
      window.addEventListener("pointerup", () => this.hooks.create(day.getTime(), addDays(day, 1).getTime(), true, ghost), { once: true });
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
