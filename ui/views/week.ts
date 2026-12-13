// Week and Day views (SPEC.md §6.2): the time grid, the all-day lane and the now line, plus
// the pointer interactions on them (create by drag or click, move, resize).

import type { Bar, Block, CalEvent, RangeView } from "../api";
import { el, eventClasses, state, titleNode, type Period } from "../state";
import {
  addDays,
  atMinutes,
  formatTime,
  hourLabel,
  hourIn,
  isWeekend,
  MINUTE,
  minutesOfDay,
  prefs,
  sameDay,
  snap,
  weekNumber,
  weekdayShort,
  zoneLabel,
} from "../time";

export interface GridHooks {
  /** An event was clicked (null: empty space). */
  select: (id: string | null) => void;
  /** A new event was drawn or clicked; `ghost` is the block to anchor the popover to. */
  create: (start: number, end: number, allDay: boolean, ghost: HTMLElement) => void;
  /** An event was dragged or resized to new times; `allDay` when a timed event was dropped
   *  on the all-day lane (`start` and `end` are then that day's bounds). */
  move: (id: string, start: number, end: number, allDay?: boolean) => void;
  /** Right-click on an event. */
  context: (id: string) => void;
  /** Double-click on a day header: Day view for that day. */
  openDay: (day: Date) => void;
  /** Whether a click on empty space should only dismiss (details or a popover open). */
  dismissing: () => boolean;
}

/** All-day rows shown before "+N more". */
const LANE_ROWS = 3;
const BAR_HEIGHT = 18;
/** Pointer travel before a press becomes a drag. */
const DRAG_THRESHOLD = 4;

export class TimeGrid {
  readonly root = el("div", "timegrid-view");
  private period!: Period;
  private range!: RangeView;
  private body!: HTMLElement;
  private cols: HTMLElement[] = [];
  private scroller!: HTMLElement;
  /** The all-day lane as toggled by hand; null: as `[view] expand_all_day` says. */
  private laneToggled: boolean | null = null;
  private nowLines: HTMLElement[] = [];
  /** The all-day lane and how many rows it shows, for a timed event dragged onto it. */
  private lane: HTMLElement | null = null;
  private laneRows = 0;
  /** Keeps the rows above the grid as wide as the grid when its scroll bar takes room. */
  private readonly scrollbar = new ResizeObserver(() => {
    this.fitScrollbar();
    this.fitHours();
  });

  constructor(private readonly hooks: GridHooks) {
    this.root.style.display = "contents";
  }

  private get laneExpanded(): boolean {
    return this.laneToggled ?? !!state.cfg.view.expand_all_day;
  }

  /** Forgets a toggle by hand, so the lane follows the setting again. */
  resetLane(): void {
    this.laneToggled = null;
  }

  /** Draws the period; `scroll` re-positions the scroll offset (a period was opened afresh). */
  render(period: Period, range: RangeView, scroll: boolean): void {
    this.period = period;
    this.range = range;
    // The scroll offset stays from one period to the next, so the hours don't jump under a
    // slide; only `scroll` (Today, a date, another view) or the first draw positions it.
    const first = !this.scroller?.isConnected;
    const previousTop = this.scroller?.scrollTop ?? 0;
    this.root.replaceChildren(this.head(), this.allDay(), this.grid());
    this.scrollbar.disconnect();
    this.scrollbar.observe(this.scroller);
    this.fitScrollbar();
    this.fitHours();
    if (scroll || first) this.scrollInitial();
    else this.scroller.scrollTop = previousTop;
    this.updateNow();
  }

  /** With scroll bars always shown (a macOS setting, or a mouse), the grid's scroll bar takes
   *  room beside the day columns: the header and the all-day lane leave the same room, so
   *  their columns line up with the grid's. */
  private fitScrollbar(): void {
    if (!this.scroller?.isConnected) return;
    const width = this.scroller.offsetWidth - this.scroller.clientWidth;
    this.root.style.setProperty("--scrollbar", `${Math.max(0, width)}px`);
  }

  /** With `[view] visible_hours`, makes the hours as tall as it takes for that many to fill
   *  the grid's height, keeping the hour at the top of the grid in place. */
  fitHours(): void {
    const n = state.cfg.view.visible_hours;
    if (!n || !this.scroller?.isConnected) return;
    const height = this.scroller.clientHeight;
    if (height <= 0) return;
    const hour = Math.max(16, height / n);
    const root = document.documentElement;
    const before = parseFloat(getComputedStyle(root).getPropertyValue("--hour")) || hour;
    if (Math.abs(before - hour) < 0.25) return;
    const top = this.scroller.scrollTop;
    root.style.setProperty("--hour", `${hour}px`);
    this.scroller.scrollTop = (top / before) * hour;
  }

  private days(): Date[] {
    return this.period.shown.map((i) => addDays(this.period.first, i));
  }

  private head(): HTMLElement {
    const head = el("div", "grid-head");
    const gutter = el("div", "gutter");
    if (prefs.weekNumbers && this.period.days === 7) {
      gutter.append(el("span", "wk-num", `W${weekNumber(this.period.first)}`));
    }
    const heads = el("div", "day-heads");
    const today = new Date(state.now);
    for (const day of this.days()) {
      const h = el("div", "day-head");
      if (sameDay(day, today)) h.classList.add("today");
      else if (day.getTime() < today.getTime()) h.classList.add("past");
      h.append(el("span", "", weekdayShort(day)), el("span", "num", String(day.getDate())));
      h.addEventListener("dblclick", () => this.hooks.openDay(day));
      heads.append(h);
    }
    head.append(gutter, heads);
    return head;
  }

  // ---- all-day lane ----

  private allDay(): HTMLElement {
    const lane = el("div", "allday-row");
    const gutter = el("div", "gutter");
    const body = el("div", "allday-lane");
    const cols = el("div", "allday-cols");
    const days = this.days();
    days.forEach((d) => {
      const c = el("div");
      if (isWeekend(d)) c.classList.add("weekend");
      cols.append(c);
    });
    body.append(cols);

    // Map period days to shown columns (Week without weekends skips two).
    const colOf = new Map(this.period.shown.map((d, i) => [d, i]));
    const visible: { bar: Bar; from: number; to: number }[] = [];
    for (const bar of this.range.bars) {
      let from = -1;
      let to = -1;
      for (let d = bar.start_day; d < bar.end_day; d++) {
        const c = colOf.get(d);
        if (c === undefined) continue;
        if (from < 0) from = c;
        to = c + 1;
      }
      if (from >= 0) visible.push({ bar, from, to });
    }
    const rows = visible.reduce((m, v) => Math.max(m, v.bar.row + 1), 0);
    const limit = this.laneExpanded || rows <= LANE_ROWS ? rows : LANE_ROWS - 1;
    const n = days.length;
    for (const { bar, from, to } of visible) {
      if (bar.row >= limit) continue;
      const e = state.events.get(bar.id);
      if (!e) continue;
      const b = el("div", "bar");
      b.classList.add(...eventClasses(e, state.now));
      b.dataset.id = e.id;
      b.style.setProperty("--cal", e.color);
      b.style.left = `calc(${(from / n) * 100}% + 2px)`;
      b.style.width = `calc(${((to - from) / n) * 100}% - 4px)`;
      b.style.top = `${2 + bar.row * BAR_HEIGHT}px`;
      b.append(titleNode(e));
      b.title = e.title;
      body.append(b);
    }
    if (rows > limit || this.laneExpanded) {
      // "+N more" per column for the hidden rows, or a "less" toggle when expanded.
      if (!this.laneExpanded) {
        const hidden = new Array<number>(n).fill(0);
        for (const { bar, from, to } of visible) {
          if (bar.row < limit) continue;
          for (let c = from; c < to; c++) hidden[c]++;
        }
        hidden.forEach((count, c) => {
          if (!count) return;
          const more = el("button", "more-lane", `+${count} more`);
          more.type = "button";
          more.style.left = `calc(${(c / n) * 100}% + 2px)`;
          more.style.top = `${2 + limit * BAR_HEIGHT}px`;
          more.addEventListener("click", () => this.toggleLane());
          body.append(more);
        });
      }
      if (rows > LANE_ROWS) {
        const toggle = el("button", "", this.laneExpanded ? "less" : "");
        toggle.type = "button";
        toggle.addEventListener("click", () => this.toggleLane());
        gutter.append(toggle);
      }
    }
    if (!gutter.childElementCount) gutter.textContent = "all-day";
    const shownRows = this.laneExpanded ? rows : Math.min(rows, LANE_ROWS);
    body.style.height = `${Math.max(1, shownRows) * BAR_HEIGHT + 4}px`;
    this.lane = body;
    this.laneRows = shownRows;
    lane.append(gutter, body);
    this.laneEvents(body);
    return lane;
  }

  private toggleLane(): void {
    this.laneToggled = !this.laneExpanded;
    this.render(this.period, this.range, false);
  }

  private laneEvents(body: HTMLElement): void {
    body.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      const target = e.target as HTMLElement;
      if (target.closest(".more-lane")) return;
      const bar = target.closest<HTMLElement>(".bar");
      const rect = body.getBoundingClientRect();
      const n = this.period.shown.length;
      const colAt = (x: number) => Math.max(0, Math.min(n - 1, Math.floor(((x - rect.left) / rect.width) * n)));
      const startCol = colAt(e.clientX);
      if (bar) {
        const ev = state.events.get(bar.dataset.id!);
        if (!ev) return;
        e.preventDefault();
        let moved = false;
        let delta = 0;
        const left = bar.offsetLeft;
        const colWidth = rect.width / n;
        const move = (m: PointerEvent) => {
          if (!moved && Math.abs(m.clientX - e.clientX) < DRAG_THRESHOLD) return;
          if (!ev.writable) return;
          moved = true;
          document.body.classList.add("dragging");
          // Above the other bars, so it shows on a day that has one in the same row.
          bar.classList.add("dragging");
          delta = colAt(m.clientX) - startCol;
          bar.style.left = `${left + delta * colWidth}px`;
        };
        const up = () => {
          window.removeEventListener("pointermove", move);
          window.removeEventListener("pointerup", up);
          document.body.classList.remove("dragging");
          if (!moved) {
            this.hooks.select(ev.id);
            return;
          }
          const days = this.period.shown[startCol + delta] - this.period.shown[startCol];
          if (!days) {
            this.render(this.period, this.range, false);
            return;
          }
          this.hooks.move(ev.id, shiftDays(ev.start, days), shiftDays(ev.end, days));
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
      const day = addDays(this.period.first, this.period.shown[startCol]);
      const ghost = el("div", "bar ghost");
      ghost.style.setProperty("--cal", defaultColor());
      ghost.style.left = `calc(${(startCol / n) * 100}% + 2px)`;
      ghost.style.width = `calc(${100 / n}% - 4px)`;
      ghost.style.top = "2px";
      ghost.textContent = "New event";
      body.append(ghost);
      // On release, like a click on the time grid: a sheet opened while the button is still
      // down loses the focus of its title field to the click.
      window.addEventListener("pointerup", () => this.hooks.create(day.getTime(), addDays(day, 1).getTime(), true, ghost), { once: true });
    });
    body.addEventListener("contextmenu", (e) => {
      const bar = (e.target as HTMLElement).closest<HTMLElement>(".bar");
      if (!bar?.dataset.id) return;
      e.preventDefault();
      this.hooks.context(bar.dataset.id);
    });
  }

  // ---- time grid ----

  private grid(): HTMLElement {
    const scroller = el("div", "scroller");
    const grid = el("div", "timegrid");
    const gutter = el("div", "gutter hours");
    const tz2 = state.cfg.view.secondary_timezone;
    document.body.classList.toggle("with-tz2", !!tz2);
    const base = atMinutes(this.period.first, 0);
    for (let h = 1; h < 24; h++) {
      const label = el("span", "hour-label tabular", hourLabel(h));
      label.style.top = `calc(var(--hour) * ${h})`;
      gutter.append(label);
    }
    if (tz2) {
      const col = el("div", "tz-col");
      for (let h = 1; h < 24; h++) {
        const label = el("span", "hour-label tabular", hourIn(base + h * 60 * MINUTE, tz2));
        label.style.top = `calc(var(--hour) * ${h})`;
        col.append(label);
      }
      const name = el("span", "tz-name", zoneLabel(tz2));
      name.style.top = "4px";
      col.append(name);
      gutter.append(col);
    }
    const body = el("div", "grid-body");
    const cols = el("div", "cols");
    const days = this.days();
    this.cols = days.map((d, i) => {
      const c = el("div", "col");
      c.dataset.col = String(i);
      if (isWeekend(d) && days.length > 1) c.classList.add("weekend");
      cols.append(c);
      return c;
    });
    const colOf = new Map(this.period.shown.map((d, i) => [d, i]));
    for (const b of this.range.blocks) {
      const c = colOf.get(b.day);
      const e = state.events.get(b.id);
      if (c === undefined || !e) continue;
      this.cols[c].append(this.block(e, b));
    }
    this.nowLines = [];
    const now = el("div", "now-line");
    now.hidden = true;
    body.append(cols, now);
    this.nowLines.push(now);
    grid.append(gutter, body);
    scroller.append(grid);
    this.body = body;
    this.scroller = scroller;
    this.pointer(body);
    return scroller;
  }

  private block(e: CalEvent, b: Block): HTMLElement {
    const node = el("div", "event");
    node.classList.add(...eventClasses(e, state.now));
    if (b.height_min < 30) node.classList.add("short");
    node.dataset.id = e.id;
    node.style.setProperty("--cal", e.color);
    node.style.top = `calc(var(--hour) * ${b.top_min / 60})`;
    node.style.height = `calc(var(--hour) * ${Math.max(b.height_min, 15) / 60} - 1px)`;
    node.style.left = `calc(${(b.col / b.cols) * 100}% + 1px)`;
    node.style.width = `calc(${(b.span / b.cols) * 100}% - 3px)`;
    node.append(titleNode(e), el("div", "time", timeText(e)));
    node.title = `${e.title}\n${timeText(e)}`;
    if (e.writable && !b.continued_after) node.append(el("div", "handle bottom"));
    if (e.writable && !b.continued_before) node.append(el("div", "handle top"));
    return node;
  }

  /** Scrolls so now sits a third of the way down (current period), else to the day start hour. */
  scrollInitial(): void {
    const hour = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--hour")) || 48;
    const today = new Date(state.now);
    const inPeriod = this.days().some((d) => sameDay(d, today));
    const top = inPeriod
      ? (minutesOfDay(state.now) / 60) * hour - this.scroller.clientHeight / 3
      : state.cfg.view.day_start_hour * hour;
    this.scroller.scrollTop = Math.max(0, top);
  }

  /** Scrolls an event's block into view. */
  reveal(id: string): void {
    const node = this.body?.querySelector<HTMLElement>(`.event[data-id="${CSS.escape(id)}"]`);
    if (!node) return;
    const top = node.offsetTop;
    if (top < this.scroller.scrollTop || top > this.scroller.scrollTop + this.scroller.clientHeight - 40) {
      this.scroller.scrollTop = Math.max(0, top - this.scroller.clientHeight / 3);
    }
  }

  /** Moves the now line and re-dims past events (once a minute). */
  updateNow(): void {
    const line = this.nowLines[0];
    if (!line) return;
    const today = new Date(state.now);
    const days = this.days();
    const i = days.findIndex((d) => sameDay(d, today));
    if (i < 0) {
      line.hidden = true;
    } else {
      line.hidden = false;
      line.style.top = `calc(var(--hour) * ${minutesOfDay(state.now) / 60})`;
      // A faint line across the week and a solid one with a dot across today.
      const n = days.length;
      line.style.left = "0";
      line.style.right = "0";
      let solid = line.querySelector<HTMLElement>(".now-line");
      if (!solid) {
        solid = el("div", "now-line today");
        line.append(solid);
      }
      solid.style.top = "-1px";
      solid.style.left = `${(i / n) * 100}%`;
      solid.style.right = `${((n - i - 1) / n) * 100}%`;
      if (n === 1) line.style.borderTopColor = "transparent";
    }
    for (const node of this.root.querySelectorAll<HTMLElement>(".event[data-id], .bar[data-id]")) {
      const e = state.events.get(node.dataset.id!);
      if (e) node.classList.toggle("past", e.end <= state.now);
    }
  }

  // ---- pointer: create, move, resize ----

  private pointer(body: HTMLElement): void {
    body.addEventListener("contextmenu", (e) => {
      const node = (e.target as HTMLElement).closest<HTMLElement>(".event[data-id]");
      if (!node) return;
      e.preventDefault();
      this.hooks.context(node.dataset.id!);
    });
    body.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      const target = e.target as HTMLElement;
      const node = target.closest<HTMLElement>(".event[data-id]");
      // Geometry is read once per gesture: no layout reads while dragging.
      const rect = body.getBoundingClientRect();
      const n = this.cols.length;
      const hour = rect.height / 24;
      const colAt = (x: number) => Math.max(0, Math.min(n - 1, Math.floor(((x - rect.left) / rect.width) * n)));
      const minAt = (y: number) => ((y - rect.top) / hour) * 60;
      const step = (ev: PointerEvent) => (ev.altKey ? 5 : state.cfg.events.snap_minutes || 15);
      if (node) {
        e.preventDefault();
        const ev = state.events.get(node.dataset.id!);
        if (!ev) return;
        const handle = target.closest(".handle");
        const mode = handle?.classList.contains("top") ? "top" : handle ? "bottom" : "move";
        this.dragEvent(e, node, ev, mode, { colAt, minAt, step, rect });
        return;
      }
      if (this.hooks.dismissing()) {
        this.hooks.select(null);
        return;
      }
      e.preventDefault();
      this.dragCreate(e, { colAt, minAt, step, rect });
    });
  }

  private dragCreate(e: PointerEvent, g: Geometry): void {
    const col = g.colAt(e.clientX);
    const day = addDays(this.period.first, this.period.shown[col]);
    const anchor = Math.floor(g.minAt(e.clientY) / g.step(e)) * g.step(e);
    let from = anchor;
    let to = anchor + (state.cfg.events.default_duration || 30);
    let moved = false;
    const ghost = el("div", "event ghost");
    ghost.style.setProperty("--cal", defaultColor());
    ghost.style.left = "1px";
    ghost.style.width = "calc(100% - 3px)";
    const title = el("div", "title", "New event");
    const time = el("div", "time");
    ghost.append(title, time);
    const draw = () => {
      ghost.style.top = `calc(var(--hour) * ${from / 60})`;
      ghost.style.height = `calc(var(--hour) * ${(to - from) / 60} - 1px)`;
      ghost.classList.toggle("short", to - from < 30);
      time.textContent = `${formatTime(atMinutes(day, from))} – ${formatTime(atMinutes(day, to))}`;
    };
    draw();
    this.cols[col].append(ghost);
    const move = (m: PointerEvent) => {
      if (!moved && Math.abs(m.clientY - e.clientY) < DRAG_THRESHOLD) return;
      moved = true;
      const s = g.step(m);
      const at = Math.max(0, Math.min(24 * 60, snap(g.minAt(m.clientY), s)));
      if (at >= anchor) {
        from = anchor;
        to = Math.max(anchor + s, at);
      } else {
        from = at;
        to = anchor + s;
      }
      draw();
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      this.hooks.create(atMinutes(day, from), atMinutes(day, to), false, ghost);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  private dragEvent(e: PointerEvent, node: HTMLElement, ev: CalEvent, mode: "move" | "top" | "bottom", g: Geometry): void {
    const startCol = g.colAt(e.clientX);
    const startDay = this.period.shown[Number(node.parentElement?.dataset.col ?? startCol)];
    const dayStart = this.range.bounds[startDay];
    // The event's times as minutes from the start of the day it was grabbed on.
    const s0 = Math.round((ev.start - dayStart) / MINUTE);
    const e0 = Math.round((ev.end - dayStart) / MINUTE);
    const grab = g.minAt(e.clientY);
    let moved = false;
    let start = ev.start;
    let end = ev.end;
    const time = node.querySelector<HTMLElement>(".time");
    // Dragged above the grid, a timed event lands in the all-day lane: a bar shows where.
    const lane = mode === "move" && !ev.all_day ? this.lane : null;
    const laneBottom = this.scroller.getBoundingClientRect().top;
    const laneHeight = lane?.style.height ?? "";
    const laneRow = this.laneRows;
    let laneBar: HTMLElement | null = null;
    const leaveLane = () => {
      if (!laneBar || !lane) return;
      laneBar.remove();
      laneBar = null;
      lane.style.height = laneHeight;
      node.style.visibility = "";
    };
    const move = (m: PointerEvent) => {
      if (!moved && Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) < DRAG_THRESHOLD) return;
      if (!ev.writable) return;
      if (!moved) {
        moved = true;
        node.classList.add("dragging");
        document.body.classList.add(mode === "move" ? "dragging" : "resizing-event");
      }
      const s = g.step(m);
      const delta = snap(g.minAt(m.clientY) - grab, s);
      const day = addDays(this.period.first, startDay);
      if (mode === "move") {
        const col = g.colAt(m.clientX);
        const dayShift = this.period.shown[col] - startDay;
        const target = addDays(day, dayShift);
        if (lane && m.clientY < laneBottom) {
          if (!laneBar) {
            laneBar = el("div", "bar dragging");
            laneBar.style.setProperty("--cal", ev.color);
            laneBar.append(titleNode(ev));
            // In a row of its own under the lane's bars, which makes room for it.
            laneBar.style.top = `${2 + laneRow * BAR_HEIGHT}px`;
            lane.style.height = `${(laneRow + 1) * BAR_HEIGHT + 4}px`;
            lane.append(laneBar);
            node.style.visibility = "hidden";
          }
          const n = this.cols.length;
          laneBar.style.left = `calc(${(col / n) * 100}% + 2px)`;
          laneBar.style.width = `calc(${100 / n}% - 4px)`;
          start = atMinutes(target, 0);
          end = addDays(target, 1).getTime();
          return;
        }
        leaveLane();
        start = atMinutes(target, s0 + delta);
        end = start + (ev.end - ev.start);
        if (node.parentElement !== this.cols[col]) this.cols[col].append(node);
        node.style.left = "1px";
        node.style.width = "calc(100% - 3px)";
        const top = Math.max(0, s0 + delta);
        node.style.top = `calc(var(--hour) * ${top / 60})`;
      } else if (mode === "bottom") {
        end = Math.max(atMinutes(day, s0 + s), atMinutes(day, e0 + delta));
        const visibleTop = Math.max(0, s0);
        node.style.height = `calc(var(--hour) * ${(Math.min(24 * 60, Math.round((end - dayStart) / MINUTE)) - visibleTop) / 60} - 1px)`;
      } else {
        start = Math.min(atMinutes(day, e0 - s), atMinutes(day, s0 + delta));
        const startMin = Math.round((start - dayStart) / MINUTE);
        node.style.top = `calc(var(--hour) * ${Math.max(0, startMin) / 60})`;
        node.style.height = `calc(var(--hour) * ${(Math.min(24 * 60, e0) - Math.max(0, startMin)) / 60} - 1px)`;
      }
      if (time) time.textContent = `${formatTime(start)} – ${formatTime(end)}`;
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("dragging", "resizing-event");
      if (!moved) {
        this.hooks.select(ev.id);
        return;
      }
      if (laneBar) {
        // The bar stays where it was dropped until the change is saved and drawn.
        this.hooks.move(ev.id, start, end, true);
        return;
      }
      if (start === ev.start && end === ev.end) {
        node.classList.remove("dragging");
        this.render(this.period, this.range, false);
        return;
      }
      this.hooks.move(ev.id, start, end);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }
}

interface Geometry {
  colAt: (x: number) => number;
  minAt: (y: number) => number;
  step: (e: PointerEvent) => number;
  rect: DOMRect;
}

/** "14:00 – 15:00" */
export function timeText(e: CalEvent): string {
  if (e.all_day) return "All day";
  return `${formatTime(e.start)} – ${formatTime(e.end)}`;
}

/** `ms` moved by whole days, keeping the wall-clock time across DST changes. */
export function shiftDays(ms: number, days: number): number {
  const d = new Date(ms);
  d.setDate(d.getDate() + days);
  return d.getTime();
}

/** The color of the calendar new events go to. */
export function defaultColor(): string {
  const id = state.cfg.calendars.default;
  const cal = (id && state.calendars.get(id)) || [...state.calendars.values()].find((c) => c.writable);
  return cal?.color ?? "var(--text-muted)";
}

