// horin's main window: boot, theme, views, selection, editing, the palette and shortcuts.

import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  api,
  message,
  on,
  type Access,
  type CalEvent,
  type CalendarGroup,
  type Config,
  type Draft,
  type MainRequest,
  type McpInfo,
  type Patch,
  type Span,
  type ThemeFile,
  type View,
} from "./api";
import { About, changelogStartupAction, WhatsNew } from "./about";
import { openInLabel } from "./calendar-app";
import { handleMenu, showMenu } from "./context";
import { CreatePopover } from "./create";
import { Details } from "./details";
import { askSpan, confirm, notify } from "./dialog";
import { icons } from "./icons";
import { setLanguage, setSystemLocale } from "./i18n";
import { MiniMonth } from "./minimonth";
import { Palette, type PaletteItem } from "./palette";
import { Segmented } from "./segmented";
import { mcpActive, mcpActivityText } from "./mcp";
import { STYLES, Settings, ZOOM } from "./settings";
import { Clocks } from "./clocks";
import { Weather } from "./weather";
import { DETAILS_SIZE, resizable, scrollArrows, Sidebar, SIDEBAR_SIZE } from "./sidebar";
import {
  cacheKey,
  cached,
  cachedYear,
  clearCache,
  el,
  period,
  remember,
  rememberYear,
  state,
  step,
  stepDay,
  typing,
  writableCalendars,
} from "./state";
import {
  applyThemeColors,
  clearThemeColors,
  effectiveMode,
  migrateLegacyTheme,
  modeItems,
  onlyVariant,
  pickSection,
  themeItems,
} from "./theme";
import {
  addDays,
  applyPrefs,
  formatDay,
  setLocale,
  formatTime,
  formatWhen,
  isoDate,
  nextHalfHour,
  parseDate,
  parseIsoDate,
  periodTitle,
  sameDay,
  startOfDay,
  upcomingGroup,
} from "./time";
import { showUpdateChecked, showUpdateFailed, type UpdateChecked, type UpdateFailed } from "./updates";
import { MonthView } from "./views/month";
import { TimeGrid, type GridHooks } from "./views/week";
import { YearView } from "./views/year";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const els = {
  app: $("app"),
  sidebar: $("sidebar"),
  divider: $("sidebar-divider"),
  period: $("period"),
  view: $("view"),
  details: $("details"),
  detailsDivider: $("details-divider"),
  upcoming: $("side-upcoming"),
  onboarding: $("onboarding"),
  toast: $("toast"),
};

// ---- toast ----

let toastTimer: number | undefined;
function toast(text: string, corner = false): void {
  els.toast.textContent = text;
  els.toast.classList.toggle("corner", corner);
  els.toast.classList.add("visible");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => els.toast.classList.remove("visible"), 4000);
}

// ---- refresh ----

let refreshing = false;

/** Reloads accounts and events; the titlebar icon spins meanwhile, then a toast says so. */
async function refresh(): Promise<void> {
  if (refreshing) return;
  refreshing = true;
  const btn = $("btn-refresh");
  btn.classList.add("spinning");
  // A refresh can be instant: spin for at least one turn so it's seen.
  const turn = new Promise((r) => window.setTimeout(r, 600));
  try {
    clearCache();
    await api.refresh();
    await loadAccounts();
    await render();
    await turn;
    toast("Calendar refreshed", true);
  } catch (e) {
    toast(message(e));
  } finally {
    btn.classList.remove("spinning");
    refreshing = false;
  }
}

// ---- theme ----

let themeFile: ThemeFile | null = null;
let systemAppearance: "light" | "dark" = "light";

function applyTheme(): void {
  const cfg = state.cfg;
  const mode = effectiveMode(cfg.ui.theme, cfg.ui.mode);
  let variant: "light" | "dark" = mode === "system" ? systemAppearance : mode;
  const root = document.documentElement;
  if (themeFile) {
    variant = onlyVariant(themeFile) ?? variant;
    const { dark, colors } = pickSection(themeFile, variant);
    applyThemeColors(colors);
    root.dataset.theme = dark ? "dark" : "light";
  } else {
    clearThemeColors();
    root.dataset.theme = variant;
  }
  void getCurrentWindow()
    .setTheme(mode === "system" && !themeFile ? null : (root.dataset.theme as "light" | "dark"))
    .catch(() => {});
}

async function loadTheme(name: string): Promise<void> {
  if (name === "horin") {
    themeFile = null;
    return;
  }
  try {
    themeFile = await api.getTheme(name);
  } catch (e) {
    themeFile = null;
    toast(`Theme “${name}”: ${message(e)}`);
  }
}

// ---- views ----

const gridHooks: GridHooks = {
  select: (id) => select(id),
  create: (start, end, allDay, ghost) => startCreate(start, end, allDay, ghost),
  move: (id, start, end, allDay) => {
    const e = state.events.get(id);
    if (!e) return;
    // Turned all-day, an alert moves to the all-day default, as the All-day switch does.
    if (allDay) void updateEvent(e, { start, end, all_day: true, ...(e.alarms.length ? { alerts: [-540] } : {}) });
    else void updateEvent(e, { start, end });
  },
  context: (id) => eventMenu(id),
  openDay: (day) => {
    state.anchor = startOfDay(day);
    setView("day");
  },
  dismissing: () => dismissing(),
};
const timeGrid = new TimeGrid(gridHooks);
const monthView = new MonthView({
  ...gridHooks,
  morePopover: (p) => (morePopover = p),
});
const yearView = new YearView({
  ...gridHooks,
  openMonth: (month) => {
    state.anchor = startOfDay(month);
    setView("month");
  },
  morePopover: (p) => (morePopover = p),
});
let morePopover: HTMLElement | null = null;
let lastDismiss = 0;

function closePopovers(): void {
  monthView.closePopover();
  yearView.closePopover();
}

/** Whether a click on empty grid space should only close what is open. */
function dismissing(): boolean {
  if (performance.now() - lastDismiss < 300) return true;
  // A hidden right pane shows no event, whatever it last held.
  return (state.cfg.ui.details_visible && details.open) || create.open;
}

let renderSeq = 0;
let shownKey: string | null = null;

// ---- sliding between periods ----

/** The parts of a view that slide; the hour gutter and the weekday names stay put. A view
 *  without any of them slides whole. */
const SLIDING = ".day-heads, .allday-lane, .grid-body, .month-grid";
/** What the grid showed last, to tell a move by a few days from one by a whole period. */
let shownFirst: { view: View; first: Date } | null = null;
let sliding: { ghost: HTMLElement; animations: Animation[] } | null = null;

function viewRoot(): HTMLElement | null {
  return els.view.querySelector<HTMLElement>(":scope > :not(.slide-ghost)");
}

function endSlide(): void {
  if (!sliding) return;
  for (const a of sliding.animations) a.cancel();
  sliding.ghost.remove();
  sliding = null;
  els.view.classList.remove("sliding");
}

/** A copy of what the view shows now, to slide out while the next period slides in. */
function snapshot(): HTMLElement | null {
  endSlide();
  const root = viewRoot();
  if (!root || matchMedia("(prefers-reduced-motion: reduce)").matches) return null;
  const copy = root.cloneNode(true) as HTMLElement;
  // A copy starts unscrolled: note where the original was, to put it there once it's shown.
  const scrolled = (r: HTMLElement) => [r, ...r.querySelectorAll<HTMLElement>(".scroller")];
  const tops = scrolled(root).map((n) => n.scrollTop);
  const ghost = el("div", "slide-ghost");
  ghost.append(copy);
  ghost.dataset.tops = JSON.stringify(tops);
  return ghost;
}

/** Slides the old period (`ghost`) out and the new one in, like pages side by side. Moved by
 *  `days` columns in Week view, the columns travel just that far, so the days that stay
 *  shown glide to their new place. */
function slide(ghost: HTMLElement, dir: "next" | "prev", days: number): void {
  const root = viewRoot();
  if (!root) return;
  els.view.append(ghost);
  const copy = ghost.firstElementChild as HTMLElement;
  const tops = JSON.parse(ghost.dataset.tops ?? "[]") as number[];
  [copy, ...copy.querySelectorAll<HTMLElement>(".scroller")].forEach((n, i) => (n.scrollTop = tops[i] ?? 0));
  const parts = (r: HTMLElement) => {
    const found = [...r.querySelectorAll<HTMLElement>(SLIDING)];
    return found.length ? found : [r];
  };
  const column = root.querySelector<HTMLElement>(".cols > .col");
  const sign = dir === "next" ? 1 : -1;
  // A whole period travels the width of the part itself, so old and new stay edge to edge.
  const by = (n: HTMLElement) => sign * (days && column ? column.getBoundingClientRect().width * days : n.offsetWidth);
  const timing: KeyframeAnimationOptions = { duration: days ? 240 : 320, easing: "cubic-bezier(0.3, 0.7, 0.1, 1)" };
  els.view.classList.add("sliding");
  const animations = [
    ...parts(root).map((n) => n.animate([{ transform: `translateX(${by(n)}px)` }, { transform: "none" }], timing)),
    // By a few days the two overlap, showing the same days in the same place: the old one
    // fades away over the new one.
    ...parts(copy).map((n) =>
      n.animate([{ transform: "none", opacity: 1 }, { transform: `translateX(${-by(n)}px)`, opacity: days ? 0 : 1 }], timing),
    ),
  ];
  const current = (sliding = { ghost, animations });
  void Promise.allSettled(animations.map((a) => a.finished)).then(() => {
    if (sliding === current) endSlide();
  });
}

/** How many day columns Week view moved by, when it moved by less than a week (else 0). */
function daysMoved(first: Date): number {
  if (state.view !== "week" || shownFirst?.view !== "week") return 0;
  const days = Math.abs(Math.round((first.getTime() - shownFirst.first.getTime()) / 86_400_000));
  return days < 7 && state.cfg.view.show_weekends ? days : 0;
}

/** Draws the current period; fetches it from the core unless cached. */
async function render(opts: { scroll?: boolean; slide?: "next" | "prev" } = {}): Promise<void> {
  if (!els.onboarding.hidden) return;
  const seq = ++renderSeq;
  if (state.view !== "year") yearView.closePopover();
  const p = period(state.view, state.anchor);
  if (state.view === "year") {
    await renderYear(seq, p.first, p.days, opts.slide);
    return;
  }
  const key = cacheKey(p.first, p.days);
  let range = cached(key);
  if (!range) {
    try {
      range = await api.eventsInRange(isoDate(p.first), p.days);
    } catch (e) {
      if (seq === renderSeq) toast(message(e));
      return;
    }
    remember(key, range);
  }
  if (seq !== renderSeq) return;
  state.events = new Map(range.events.map((e) => [e.id, e]));
  const last = addDays(p.first, p.days - 1);
  els.period.textContent =
    state.view === "month" ? periodTitle(state.anchor, state.anchor) : periodTitle(p.first, last);
  viewSwitch.value = state.view;
  const fresh = shownKey !== key;
  shownKey = key;
  const ghost = opts.slide && fresh ? snapshot() : null;
  const moved = daysMoved(p.first);
  shownFirst = { view: state.view, first: p.first };
  if (state.view === "month") {
    if (!monthView.root.isConnected) els.view.replaceChildren(monthView.root);
    monthView.render(p, range, state.anchor);
  } else {
    if (!timeGrid.root.isConnected) els.view.replaceChildren(timeGrid.root);
    timeGrid.render(p, range, !!opts.scroll);
  }
  if (ghost && opts.slide) slide(ghost, opts.slide, moved);
  // Month view shows the whole mini month anyway: only a day or week is shaded.
  const shade = state.view === "month" ? [p.first, p.first] : [p.first, addDays(p.first, p.days)];
  minimonth.follow(state.anchor, shade[0], shade[1]);
  refreshDetails();
  refreshSideUpcoming();
  saveSession();
}

/** Year view: events per day over the whole year, as a heat map. */
async function renderYear(seq: number, first: Date, days: number, dir?: "next" | "prev"): Promise<void> {
  const year = first.getFullYear();
  let counts = cachedYear(year);
  if (!counts) {
    try {
      counts = await api.dayCounts(isoDate(first), days);
    } catch (e) {
      if (seq === renderSeq) toast(message(e));
      return;
    }
    rememberYear(year, counts);
  }
  if (seq !== renderSeq) return;
  state.events = new Map();
  els.period.textContent = String(year);
  viewSwitch.value = "year";
  const key = `year:${year}`;
  const fresh = shownKey !== key;
  shownKey = key;
  const ghost = dir && fresh ? snapshot() : null;
  shownFirst = null;
  if (!yearView.root.isConnected) els.view.replaceChildren(yearView.root);
  yearView.render(year, counts);
  if (ghost && dir) slide(ghost, dir, 0);
  minimonth.follow(state.anchor, first, first);
  refreshDetails();
  refreshSideUpcoming();
  saveSession();
}

/** Keeps the details panel in step: the selected event, or in Day view the next one. */
function refreshDetails(): void {
  if (!state.cfg.ui.details_visible) {
    // Nothing is shown in a hidden pane: an event left in it would swallow the next click.
    if (details.open) details.hide();
    return;
  }
  if (state.selected) {
    const e = state.events.get(state.selected);
    if (e) details.show(e);
    else if (details.id !== state.selected) void api.event(state.selected).then((full) => full && details.show(full));
    return;
  }
  if (state.view === "day") {
    const list = [...state.events.values()].sort((a, b) => a.start - b.start);
    const next = list.find((e) => e.end > state.now) ?? list[0];
    if (next) details.show(next);
    else details.hide();
    return;
  }
  details.hide();
}

let sessionTimer: number | undefined;
function saveSession(): void {
  window.clearTimeout(sessionTimer);
  sessionTimer = window.setTimeout(() => void api.setSession(state.view, isoDate(state.anchor)).catch(() => {}), 500);
}

function setView(view: View): void {
  if (state.view === view) return;
  state.view = view;
  void render({ scroll: true });
}

/** Whether Week view moves by single days now: `[view] week_step`, or the other one of the
 *  two with Shift held. */
function weekByDay(other = false): boolean {
  return state.view === "week" && (state.cfg.view.week_step === "day") !== other;
}

function go(by: number, other = false): void {
  state.anchor = weekByDay(other) ? stepDay(state.anchor, by) : step(state.view, state.anchor, by);
  void render({ slide: by > 0 ? "next" : "prev" });
}

function goTo(day: Date): void {
  state.lead = null;
  state.anchor = startOfDay(day);
  void render({ scroll: true });
}

function today(): void {
  goTo(new Date());
}

// ---- selection ----

function select(id: string | null): void {
  state.selected = id;
  for (const node of els.view.querySelectorAll<HTMLElement>("[data-id]")) {
    node.classList.toggle("selected", node.dataset.id === id);
  }
  closePopovers();
  refreshDetails();
  if (id) document.body.focus();
}

/** Opens an event by id: its period, selected, scrolled into view. */
async function openEvent(id: string): Promise<void> {
  let e: CalEvent | null = state.events.get(id) ?? null;
  if (!e) e = await api.event(id).catch(() => null);
  if (!e) {
    toast("That event no longer exists");
    return;
  }
  state.selected = e.id;
  state.anchor = startOfDay(e.start);
  await render();
  details.show(e);
  timeGrid.reveal(e.id);
}

// ---- editing ----

const warnedGuests = new Set<string>();

async function updateEvent(e: CalEvent, patch: Patch): Promise<void> {
  if (!e.writable) return;
  let span: Span | undefined;
  if (e.recurring) {
    if (patch.repeat) span = "future";
    else {
      const answer = await askSpan("Change");
      if (!answer) {
        void render();
        return;
      }
      span = answer;
    }
  }
  if (e.has_guests && e.i_organize && !warnedGuests.has(e.external_id)) {
    warnedGuests.add(e.external_id);
    await notify("This event has guests", "Guests won't get an update email from horin. Changes sync through your account.");
  }
  try {
    const updated = await api.updateEvent(e.id, patch, span);
    if (state.selected === e.id) state.selected = updated.id;
  } catch (err) {
    toast(message(err));
  }
  clearCache();
  await render();
}

let ghost: HTMLElement | null = null;
const create = new CreatePopover({
  save: (draft) => void createEvent(draft),
  closed: (saving) => {
    lastDismiss = performance.now();
    if (!saving) {
      ghost?.remove();
      ghost = null;
    }
  },
});

function startCreate(start: number, end: number, allDay: boolean, anchor: HTMLElement | null): void {
  if (!state.calendars.size || ![...state.calendars.values()].some((c) => c.writable)) {
    anchor?.remove();
    toast("No calendar to add events to");
    return;
  }
  select(null);
  ghost = anchor;
  create.show(start, end, allDay, anchor);
}

/** `C` / ⌘N: a new event at the next half hour today, or on the first day shown. */
function newEvent(): void {
  const p = period(state.view, state.anchor);
  const now = new Date(state.now);
  const shownToday = [...Array(p.days).keys()].some((i) => sameDay(addDays(p.first, i), now));
  let start = nextHalfHour(state.now);
  if (!shownToday) {
    const first =
      state.view === "month" || state.view === "year"
        ? new Date(state.anchor.getFullYear(), state.anchor.getMonth(), 1)
        : p.first;
    start = startOfDay(first).getTime() + 9 * 3_600_000;
  }
  const end = start + (state.cfg.events.default_duration || 30) * 60_000;
  startCreate(start, end, false, null);
}

async function createEvent(draft: Draft): Promise<void> {
  try {
    const e = await api.createEvent(draft);
    state.selected = e.id;
  } catch (err) {
    toast(message(err));
  } finally {
    ghost?.remove();
    ghost = null;
  }
  clearCache();
  await render();
}

async function duplicate(e: CalEvent): Promise<void> {
  const writable = state.calendars.get(e.calendar_id)?.writable;
  const fallback = writableCalendars().find((c) => c.id === state.cfg.calendars.default) ?? writableCalendars()[0];
  const target = writable ? e.calendar : (fallback?.title ?? "the default calendar");
  const ok = await confirm(
    `Duplicate “${e.title.trim() || "(No title)"}”?`,
    `A copy at ${formatWhen(e)} will be added to ${target}. You can undo this with ⌘Z.`,
    "Duplicate",
  );
  if (!ok) return;
  await createEvent({
    title: e.title,
    start: e.start,
    end: e.end,
    all_day: e.all_day,
    calendar_id: writable ? e.calendar_id : null,
    location: e.location,
    url: e.url,
    notes: e.notes,
    alerts: e.alarms,
    availability: e.availability === "free" ? "free" : "busy",
  });
}

async function deleteEvent(e: CalEvent): Promise<void> {
  if (!e.writable) return;
  const others = e.attendees.some((a) => !a.me);
  if (others) {
    const ok = await confirm(
      "Delete event for everyone?",
      "This event has guests. Deleting it can't be undone in horin, and your calendar provider may notify them.",
      "Delete",
      true,
    );
    if (!ok) return;
  }
  let span: Span | undefined;
  if (e.recurring) {
    // The span sheet (with Cancel) is the confirmation.
    const answer = await askSpan("Delete");
    if (!answer) return;
    span = answer;
  } else if (!others) {
    const ok = await confirm(
      `Delete “${e.title.trim() || "(No title)"}”?`,
      `${formatWhen(e)} · ${e.calendar}. You can undo this with ⌘Z.`,
      "Delete",
      true,
    );
    if (!ok) return;
  }
  try {
    await api.deleteEvent(e.id, span);
    if (state.selected === e.id) state.selected = null;
    if (!others) toast("Event deleted · ⌘Z to undo");
  } catch (err) {
    toast(message(err));
  }
  clearCache();
  await render();
}

async function undo(redo = false): Promise<void> {
  if (typing()) {
    document.execCommand(redo ? "redo" : "undo");
    return;
  }
  try {
    const what = await (redo ? api.redo() : api.undo());
    toast(what ? `${redo ? "Redid" : "Undid"} ${what}` : redo ? "Nothing to redo" : "Nothing to undo");
  } catch (e) {
    toast(message(e));
  }
  clearCache();
  await render();
}

function selectedEvent(): CalEvent | null {
  const id = state.selected ?? details.id;
  return id ? (state.events.get(id) ?? null) : null;
}

/** ⌘J: the selected event's meeting, else the next one. */
async function joinMeeting(): Promise<void> {
  const sel = selectedEvent();
  if (sel?.conference) {
    void api.join(sel.conference);
    return;
  }
  const data = await api.menubarData().catch(() => null);
  const next = data?.next?.event;
  if (next?.conference) void api.join(next.conference);
  else toast("No meeting to join");
}

function eventDetailsText(e: CalEvent): string {
  return [e.title || "(No title)", formatWhen(e), e.location, e.conference ?? e.url].filter(Boolean).join("\n");
}

/** Shows the event in Calendar.app or the app of `[app] open_events_in`. */
function openInCalendar(e: CalEvent): void {
  void api.openInCalendar(e.id).catch((x) => toast(message(x)));
}

function eventMenu(id: string): void {
  const e = state.events.get(id);
  if (!e) return;
  select(id);
  const link = e.conference ?? (e.url || null);
  showMenu([
    ...(e.conference ? [{ label: "Join", action: () => void api.join(e.conference!) }] : []),
    { label: openInLabel(state.cfg), action: () => openInCalendar(e) },
    { label: "Duplicate", action: () => void duplicate(e) },
    null,
    { label: "Copy Link", enabled: !!link, action: () => void navigator.clipboard.writeText(link ?? "") },
    { label: "Copy Event Details", action: () => void navigator.clipboard.writeText(eventDetailsText(e)) },
    null,
    { label: "Delete", enabled: e.writable, action: () => void deleteEvent(e) },
  ]);
}

const viewSwitch = new Segmented(
  [
    ["day", "Day", "D"],
    ["week", "Week", "W"],
    ["month", "Month", "M"],
    ["year", "Year", "Y"],
  ],
  (v) => setView(v as View),
);
viewSwitch.el.classList.add("view-switch");

/** The upcoming events of the shown period, under their heading; empty when there are none. */
function upcomingView(): HTMLElement[] {
  const out: HTMLElement[] = [];
  const upcoming = !state.cfg.ui.show_upcoming ? [] : [...state.events.values()]
    .filter((e) => e.end > state.now && e.my_status !== "declined")
    .sort((a, b) => a.start - b.start)
    .slice(0, 6);
  if (upcoming.length) {
    out.push(el("h3", "pane-heading", "Upcoming"));
    const grouped = state.cfg.ui.group_upcoming;
    let group = "";
    for (const e of upcoming) {
      const g = grouped ? upcomingGroup(e.start, state.now) : "";
      if (g !== group) out.push(el("div", "pane-group", (group = g)));
      const row = el("button", "pane-event");
      row.type = "button";
      row.style.setProperty("--cal", e.color);
      // Under "Today" or "Tomorrow" the date would only repeat the heading.
      const dateless = g === "Today" || g === "Tomorrow";
      const when = e.all_day
        ? dateless ? "All day" : formatDay(e.start)
        : dateless ? formatTime(e.start) : `${formatDay(e.start)} · ${formatTime(e.start)}`;
      row.append(el("span", "pane-bar"), el("span", "pane-title", e.title || "(No title)"), el("span", "when", when));
      row.addEventListener("click", () => select(e.id));
      out.push(row);
    }
  }
  return out;
}

/** The sidebar's upcoming events, when `[ui] upcoming_side` puts them there. */
function refreshSideUpcoming(): void {
  const rows = state.cfg.ui.upcoming_side === "left" ? upcomingView() : [];
  els.upcoming.replaceChildren(...rows);
  // With the calendar list in the right pane, this takes its place and keeps the rest of the
  // sidebar at the bottom, even when empty.
  els.upcoming.parentElement!.hidden = !rows.length && state.cfg.ui.calendars_side !== "right";
}

/** The right pane with no event selected: what's next, and the keys worth knowing. */
function idleView(): HTMLElement[] {
  const out = state.cfg.ui.upcoming_side === "left" ? [] : upcomingView();
  if (!state.cfg.ui.show_shortcuts) return out;
  out.push(el("h3", "pane-heading", "Useful shortcuts"));
  const keys: [string, string[]][] = [
    ["Command menu", ["⌘", "K"]],
    ["New event", ["C"]],
    ["Go to today", ["T"]],
    ["Go to date", ["G"]],
    ["Day · Week · Month · Year", ["D", "W", "M", "Y"]],
    ["Previous · next", ["K", "J"]],
    [state.cfg.view.week_step === "day" ? "Week view: by a week" : "Week view: by a day", ["⇧", "K", "J"]],
    ["Text size", ["⌘", "+", "−"]],
    ["Toggle sidebar", ["⌘", "\\"]],
    ["Toggle right pane", ["⌘", "⌥", "\\"]],
    ["Join meeting", ["⌘", "J"]],
  ];
  for (const [label, combo] of keys) {
    const row = el("div", "shortcut");
    const k = el("span", "keys");
    for (const key of combo) k.append(el("kbd", "", key));
    row.append(el("span", "", label), k);
    out.push(row);
  }
  return out;
}

// ---- panels ----

const details = new Details($("details-body"), {
  idle: () => idleView(),
  update: (e, patch) => updateEvent(e, patch),
  join: (url) => void api.join(url),
  openUrl: (url) => void api.openUrl(url).catch((e) => toast(message(e))),
  openLocation: (loc) => void api.openLocation(loc),
  duplicate: (e) => void duplicate(e),
  remove: (e) => void deleteEvent(e),
});

const minimonth = new MiniMonth($("minimonth"), (day) => goTo(day));
const sidebar = new Sidebar($("calendars"), {
  changed: () => {
    clearCache();
    void render();
  },
  toast,
});

const clocks = new Clocks($("clocks"), {
  save: (zones) => settings_change((c) => (c.ui.time_zones = zones)),
});

const weather = new Weather($("weather"), {
  hide: () => settings_change((c) => (c.ui.show_weather = false)),
});

const settings = new Settings($("settings"), $("settings-body"), {
  exit: () => settings.hide(),
  editFile: () => {
    settings.hide();
    void api.openConfigFile().catch((e) => toast(message(e)));
  },
  change: (edit) => {
    const next: Config = structuredClone(state.cfg);
    edit(next);
    void api.setConfig(next).catch((e) => toast(message(e)));
  },
  checkUpdates: () => void checkForUpdates(),
  testAlert: () =>
    void api.testNotification().then(
      async (result) => {
        if (result === "sent") {
          toast("Test alert sent. Nothing shown? Check horin in System Settings → Notifications.");
          return;
        }
        const open = await confirm(
          "Notifications are off for horin",
          "Turn on Allow Notifications for horin in System Settings → Notifications to get event alerts.",
          "Open Notification Settings",
        );
        if (open) await api.openSystemSettings("notifications").catch((e) => toast(message(e)));
      },
      (e) => toast(message(e)),
    ),
  locationAllowed: () => void weather.refresh(),
  toast,
  installCli,
  uninstallCli,
});
$("settings-close").addEventListener("click", () => settings.hide());

const whatsNew = new WhatsNew($("whatsnew"), $("whatsnew-body"), $("whatsnew-close"));
const about = new About($("about"), $("about-body"), $("about-close"), {
  changelog: () => {
    about.hide();
    void whatsNew.show();
  },
  checkUpdates: () => {
    about.hide();
    void checkForUpdates();
  },
});

/** The config before anything is changed, for the settings' "Reset to default". */
let defaultConfig: Config | null = null;

async function openSettings(tab?: string): Promise<void> {
  const themes = await api.listThemes().catch(() => []);
  defaultConfig ??= await api.defaultConfig().catch(() => null);
  settings.show(themes, tab, defaultConfig);
}

async function checkForUpdates(): Promise<void> {
  await api.checkForUpdates().catch((e) => toast(message(e)));
}

// ---- command palette ----

const palette = new Palette(() => {});

function commandItems(): PaletteItem[] {
  const items: [string, string, string?][] = [
    ["new", "New Event", "C"],
    ["today", "Go to Today", "T"],
    ["goto", "Go to Date…", "G"],
    ["view-day", "Day View", "D"],
    ["view-week", "Week View", "W"],
    ["view-month", "Month View", "M"],
    ["view-year", "Year View", "Y"],
    ["text-bigger", "Make Text Bigger", "⌘+"],
    ["text-smaller", "Make Text Smaller", "⌘-"],
    ["text-reset", "Actual Text Size", "⌘0"],
    ["sidebar", "Toggle Sidebar", "⌘\\"],
    ["details", "Toggle Details", "⌘⌥\\"],
    ["save-group", "Save Visible Calendars as Group…"],
    ["add-time-zone", "Add Time Zone…"],
    ["weather", "Toggle Weather"],
    ["refresh", "Refresh", "⌘R"],
    ["theme", "Switch Theme…"],
    ["appearance", "Switch Appearance…", "⌘⇧L"],
    ["settings", "Settings…", "⌘,"],
    ["menubar", "Menu Bar Style…"],
    ["join", "Join Meeting", "⌘J"],
    // Acts on the selected event, so it's only there with one.
    ...(selectedEvent() ? [["open-in-calendar", openInLabel(state.cfg)] as [string, string]] : []),
    ["undo", "Undo", "⌘Z"],
    ["redo", "Redo", "⌘⇧Z"],
    ["mcp", "MCP Server Settings…"],
    ["whats-new", "What's New"],
    ["about", "About horin"],
    ["check-updates", "Check for Updates…"],
    cliInstalled ? ["uninstall-cli", "Uninstall Command Line Tool…"] : ["install-cli", "Install Command Line Tool…"],
  ];
  const out: PaletteItem[] = items.map(([id, label, shortcut]) => ({ id: `cmd:${id}`, label, shortcut }));
  for (const g of calendarGroups()) {
    out.push({
      id: `grp:${g.name}`,
      label: `Show Group: ${g.name}`,
      ...(sidebar.showsGroup(g) ? { detail: "current" } : {}),
    });
  }
  for (const a of state.accounts) {
    for (const c of a.calendars) {
      if (c.excluded) continue;
      out.push({
        id: `cal:${c.id}`,
        label: `${c.visible ? "Hide" : "Show"} calendar ${c.title}`,
        detail: a.title,
        color: c.color,
      });
    }
  }
  return out;
}

/** The groups in config.toml; one without a name can't be chosen. */
function calendarGroups(): CalendarGroup[] {
  return (state.cfg.calendars.groups ?? []).filter((g) => g.name.trim());
}

const found = new Map<string, CalEvent>();
let searchSeq = 0;

function openPalette(): void {
  found.clear();
  void palette.open(commandItems(), {
    kind: "commands",
    placeholder: "Type a command or search events…",
    empty: "No matches",
    pick: (id) => void runPaletteItem(id),
    append: async (query) => {
      if (query.length < 2) return [];
      const seq = ++searchSeq;
      const res = await api.searchEvents(query, seq).catch(() => null);
      if (!res || res.seq !== searchSeq) return [];
      return res.events.map((e, i) => {
        found.set(e.id, e);
        const lower = e.title.toLowerCase();
        const at = lower.indexOf(query.toLowerCase());
        return {
          id: `ev:${e.id}`,
          label: e.title || "(No title)",
          aside: e.all_day ? formatDay(e.start, true) : `${formatDay(e.start, true)} · ${formatTime(e.start)}`,
          color: e.color,
          ...(at >= 0 ? { match: [at, at + query.length] as [number, number] } : {}),
          ...(i === 0 ? { section: "Events" } : {}),
        };
      });
    },
  });
}

async function runPaletteItem(id: string): Promise<void> {
  if (id.startsWith("ev:")) {
    await openEvent(id.slice(3));
    return;
  }
  if (id.startsWith("cal:")) {
    const cal = state.calendars.get(id.slice(4));
    if (!cal) return;
    await api.setCalendarVisible(cal.id, !cal.visible).catch((e) => toast(message(e)));
    await loadAccounts();
    clearCache();
    await render();
    return;
  }
  if (id.startsWith("grp:")) {
    const group = calendarGroups().find((g) => g.name === id.slice(4));
    if (group) await sidebar.showGroup(group);
    return;
  }
  command(id.slice(4));
}

function saveGroupPalette(): void {
  const visible = sidebar.visibleIds();
  if (!visible.length) {
    toast("No calendars are visible");
    return;
  }
  void palette.open([], {
    kind: "save-group",
    placeholder: "Save visible calendars as group…",
    empty: "",
    prompt: "Type a name for the group",
    pick: (name) =>
      void api.saveCalendarGroup(name, visible).then(
        () => toast(`Saved group “${name}”`),
        (e) => toast(message(e)),
      ),
    live: (name) => {
      if (!name) return [];
      const exists = calendarGroups().some((g) => g.name === name);
      const count = `${visible.length} ${visible.length === 1 ? "calendar" : "calendars"}`;
      return [{ id: name, label: `${exists ? "Replace" : "Save"} Group: ${name}`, detail: count }];
    },
  });
}

function goToDatePalette(): void {
  void palette.open([], {
    kind: "date",
    placeholder: "Go to date: dec 24, 2026-12-24, +3d, next mon…",
    empty: "Not a date",
    prompt: "Type a date",
    pick: (id) => {
      const d = parseIsoDate(id);
      if (d) goTo(d);
    },
    live: (query) => {
      const d = parseDate(query);
      return d ? [{ id: isoDate(d), label: formatDay(d, true) }] : [];
    },
  });
}

async function themePalette(): Promise<void> {
  const names = await api.listThemes().catch(() => []);
  const current = migrateLegacyTheme(state.cfg.ui.theme, state.cfg.ui.mode).theme;
  const items = themeItems(names, current);
  const original = themeFile;
  void palette.open(items, {
    kind: "themes",
    placeholder: "Switch theme…",
    empty: "No themes",
    selected: Math.max(0, items.findIndex((i) => i.id === current)),
    onHighlight: (name) => void previewTheme(name),
    cancel: () => {
      themeFile = original;
      applyTheme();
    },
    pick: (name) => settings_change((c) => {
      c.ui.mode = effectiveMode(c.ui.theme, c.ui.mode);
      c.ui.theme = name;
    }),
  });
}

let previewSeq = 0;
async function previewTheme(name: string): Promise<void> {
  const seq = ++previewSeq;
  const file = name === "horin" ? null : await api.getTheme(name).catch(() => null);
  if (seq !== previewSeq) return;
  themeFile = file;
  applyTheme();
}

function appearancePalette(): void {
  const current = effectiveMode(state.cfg.ui.theme, state.cfg.ui.mode);
  const items = modeItems(current);
  const original = state.cfg.ui.mode;
  void palette.open(items, {
    kind: "modes",
    placeholder: "Switch appearance…",
    empty: "",
    selected: Math.max(0, items.findIndex((i) => i.id === current)),
    onHighlight: (mode) => {
      state.cfg.ui.mode = mode as Config["ui"]["mode"];
      applyTheme();
    },
    cancel: () => {
      state.cfg.ui.mode = original;
      applyTheme();
    },
    pick: (mode) => {
      state.cfg.ui.mode = original;
      settings_change((c) => {
        c.ui.theme = migrateLegacyTheme(c.ui.theme, c.ui.mode).theme;
        c.ui.mode = mode as Config["ui"]["mode"];
      });
    },
  });
}

function menubarPalette(): void {
  const items: PaletteItem[] = STYLES.map(([id, label]) => ({
    id,
    label,
    ...(state.cfg.menubar.style === id ? { detail: "current" } : {}),
  }));
  void palette.open(items, {
    kind: "menubar",
    placeholder: "Menu bar style…",
    empty: "",
    selected: Math.max(0, items.findIndex((i) => i.id === state.cfg.menubar.style)),
    pick: (style) => settings_change((c) => (c.menubar.style = style as Config["menubar"]["style"])),
  });
}

function settings_change(edit: (cfg: Config) => void): void {
  const next: Config = structuredClone(state.cfg);
  edit(next);
  void api.setConfig(next).catch((e) => toast(message(e)));
}

// ---- commands (menu, palette, keys) ----

function command(id: string): void {
  switch (id) {
    case "new":
    case "new-event":
      newEvent();
      break;
    case "today":
      today();
      break;
    case "prev":
      go(-1);
      break;
    case "next":
      go(1);
      break;
    case "goto":
    case "go-to-date":
      goToDatePalette();
      break;
    case "view-day":
      setView("day");
      break;
    case "view-week":
      setView("week");
      break;
    case "view-month":
      setView("month");
      break;
    case "view-year":
      setView("year");
      break;
    case "sidebar":
    case "toggle-sidebar":
      settings_change((c) => (c.ui.sidebar_visible = !c.ui.sidebar_visible));
      break;
    case "save-group":
      saveGroupPalette();
      break;
    case "add-time-zone":
      if (!state.cfg.ui.sidebar_visible) settings_change((c) => (c.ui.sidebar_visible = true));
      requestAnimationFrame(() => clocks.startAdding());
      break;
    case "weather":
      settings_change((c) => (c.ui.show_weather = !c.ui.show_weather));
      break;
    case "details":
    case "toggle-details":
      settings_change((c) => (c.ui.details_visible = !c.ui.details_visible));
      break;
    case "refresh":
      void refresh();
      break;
    case "theme":
      void themePalette();
      break;
    case "appearance":
      appearancePalette();
      break;
    case "settings":
      void openSettings();
      break;
    case "mcp":
      void openSettings("MCP");
      break;
    case "menubar":
      menubarPalette();
      break;
    case "palette":
      if (palette.isOpen) palette.close();
      else openPalette();
      break;
    case "join":
      void joinMeeting();
      break;
    case "undo":
      void undo();
      break;
    case "redo":
      void undo(true);
      break;
    case "delete-event": {
      const e = selectedEvent();
      if (e) void deleteEvent(e);
      break;
    }
    case "open-in-calendar": {
      const e = selectedEvent();
      if (e) openInCalendar(e);
      break;
    }
    case "duplicate-event": {
      const e = selectedEvent();
      if (e) void duplicate(e);
      break;
    }
    case "text-bigger":
      textSize(ZOOM.step);
      break;
    case "text-smaller":
      textSize(-ZOOM.step);
      break;
    case "text-reset":
      textSize(0);
      break;
    case "zoom-in":
      zoom(8);
      break;
    case "zoom-out":
      zoom(-8);
      break;
    case "zoom-reset":
      zoom(0);
      break;
    case "about":
      about.show(state.version);
      break;
    case "whats-new":
      void whatsNew.show();
      break;
    case "check-updates":
      void checkForUpdates();
      break;
    case "install-cli":
      void installCli();
      break;
    case "uninstall-cli":
      void uninstallCli();
      break;
    case "website":
      void api.openUrl("https://github.com/pwittchen/horin");
      break;
  }
}

// ---- command line tool ----

/** Whether `/usr/local/bin/horin` is this app's; kept fresh by `cli://changed`. The palette
 *  offers Install or Uninstall to match. */
let cliInstalled = false;

async function installCli(): Promise<void> {
  await api.installCli().then(toast, (e) => toast(message(e)));
}

async function uninstallCli(): Promise<void> {
  await api.uninstallCli().then(toast, (e) => toast(message(e)));
}

// ---- text size ----

/** Makes the whole interface bigger or smaller (`[ui] zoom`); 0 goes back to 100%. */
function textSize(by: number): void {
  const current = state.cfg.ui.zoom;
  const next = by === 0 ? 100 : Math.max(ZOOM.min, Math.min(ZOOM.max, current + by));
  if (next === current) return;
  settings_change((c) => (c.ui.zoom = next));
  toast(`Text size ${next}%`, true);
}

// ---- zoom ----

let zoomTimer: number | undefined;
function zoom(by: number): void {
  if (state.view === "month" || state.view === "year") return;
  // With a number of hours fitted to the height, zooming shows one hour fewer or more.
  const fit = state.cfg.view.visible_hours;
  if (fit) {
    const hours = by === 0 ? fit : Math.max(4, Math.min(24, fit + (by > 0 ? -1 : 1)));
    if (hours === fit) return;
    state.cfg.view.visible_hours = hours;
    timeGrid.fitHours();
    toast(`${hours} hours in view`, true);
    window.clearTimeout(zoomTimer);
    zoomTimer = window.setTimeout(() => settings_change((c) => (c.view.visible_hours = hours)), 400);
    return;
  }
  // In a tall window the hours can be taller than set, to fill it: zooming starts from what
  // is shown, and can't make them smaller than that.
  const set = state.cfg.view.hour_height;
  const fill = timeGrid.fillHeight;
  const current = Math.max(set, fill);
  if ((by < 0 && set <= fill) || (by > 0 && current >= 96)) return;
  const next = by === 0 ? 48 : Math.max(32, Math.min(96, Math.round(current) + by));
  if (next === set) return;
  const scroller = els.view.querySelector<HTMLElement>(".scroller");
  const center = scroller ? (scroller.scrollTop + scroller.clientHeight / 2) / current : 0;
  state.cfg.view.hour_height = next;
  timeGrid.fitHours();
  if (scroller) scroller.scrollTop = center * Math.max(next, fill) - scroller.clientHeight / 2;
  window.clearTimeout(zoomTimer);
  zoomTimer = window.setTimeout(() => settings_change((c) => (c.view.hour_height = next)), 400);
}

// ---- keyboard ----

document.addEventListener("keydown", (e) => {
  if (e.defaultPrevented || palette.isOpen || settings.open || about.open || whatsNew.open) return;
  // The welcome screen covers the calendar, so its shortcuts have nothing to act on.
  if (!els.onboarding.hidden) return;
  if (document.querySelector(".sheet-scrim")) return;
  const meta = e.metaKey || e.ctrlKey;
  if (create.open) {
    if (e.key === "Escape") create.close();
    return;
  }
  if (e.key === "Escape") {
    if (morePopover) {
      closePopovers();
      return;
    }
    if (typing()) {
      (document.activeElement as HTMLElement).blur();
      return;
    }
    if (state.selected || details.open) select(null);
    if (state.view === "day") details.hide();
    return;
  }
  if (typing() || create.open) return;
  if (meta) {
    // ⌘-shortcuts come through the native menu; these have no menu item.
    if (e.key === "Enter") e.preventDefault();
    return;
  }
  if (e.altKey) {
    document.body.classList.add("alt");
    return;
  }
  const map: Record<string, string> = {
    c: "new",
    t: "today",
    k: "prev",
    j: "next",
    ArrowLeft: "prev",
    ArrowRight: "next",
    d: "view-day",
    w: "view-week",
    m: "view-month",
    y: "view-year",
    g: "goto",
  };
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (key === "Backspace" || key === "Delete") {
    e.preventDefault();
    command("delete-event");
    return;
  }
  const id = map[key];
  if (!id) return;
  if (e.shiftKey) {
    // Shift with the arrows (or J / K) in Week view: a day instead of a week, or the reverse.
    if (state.view !== "week" || (id !== "prev" && id !== "next")) return;
    e.preventDefault();
    go(id === "next" ? 1 : -1, true);
    return;
  }
  e.preventDefault();
  command(id);
});
document.addEventListener("keydown", (e) => document.body.classList.toggle("alt", e.altKey));
document.addEventListener("keyup", (e) => document.body.classList.toggle("alt", e.altKey));
window.addEventListener("blur", () => document.body.classList.remove("alt"));

// Clicks outside the "+N more" popover close it.
document.addEventListener(
  "pointerdown",
  (e) => {
    if (morePopover && !morePopover.contains(e.target as Node)) {
      closePopovers();
      lastDismiss = performance.now();
    }
  },
  true,
);

// ---- swipe ----

let swipe = 0;
let swipeLock = 0;
els.view.addEventListener(
  "wheel",
  (e) => {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
    e.preventDefault();
    const now = performance.now();
    if (now < swipeLock) return;
    swipe += e.deltaX;
    if (Math.abs(swipe) > 80) {
      go(swipe > 0 ? 1 : -1);
      swipe = 0;
      // Day by day, a long swipe keeps going; a whole period at a time, one swipe is one move.
      swipeLock = now + (weekByDay() ? 180 : 450);
    }
  },
  { passive: false },
);

// ---- title bar ----

function setupChrome(): void {
  const set = (id: string, svg: string, run: () => void) => {
    const b = $(id);
    b.innerHTML = svg;
    b.addEventListener("click", run);
  };
  set("btn-sidebar", icons.sidebar, () => command("toggle-sidebar"));
  set("btn-sidebar-in", icons.sidebar, () => command("toggle-sidebar"));
  set("btn-details", icons.sidebarRight, () => command("toggle-details"));
  set("btn-details-in", icons.sidebarRight, () => command("toggle-details"));
  set("btn-prev", icons.chevronLeft, () => go(-1));
  set("btn-next", icons.chevronRight, () => go(1));
  $("btn-today").addEventListener("click", today);
  set("btn-refresh", icons.refresh, () => command("refresh"));
  $("btn-refresh").append("Refresh", el("kbd", "", "⌘R"));
  set("btn-search", icons.search, () => command("palette"));
  set("btn-new", icons.compose, () => command("new"));
  set("btn-find", icons.search, () => command("palette"));
  $("btn-find").append(el("span", "", "Search events"), el("kbd", "", "⌘K"));
  set("btn-appearance", icons.appearance, appearancePalette);
  set("btn-settings", icons.sliders, () => void openSettings());
  $("btn-settings").append("Settings");
  set("mcp-indicator", icons.plug, () => void openSettings("MCP"));
  set("update-indicator", icons.download, () => void updateIndicatorClicked());
  $("update-indicator").append(el("span", "label"));
  for (const id of ["about-close", "whatsnew-close", "settings-close"]) $(id).innerHTML = icons.close;
  $("view-switch").append(viewSwitch.el);
  // Squeezed by the rest of the sidebar, these lists scroll: arrows show there is more.
  scrollArrows(els.upcoming, els.upcoming.parentElement!, "upcoming events");
  scrollArrows($("clocks"), $("clocks").parentElement!, "time zones");
  resizable(els.divider, SIDEBAR_SIZE, (width) => settings_change((c) => (c.ui.sidebar_width = width)));
  resizable(els.detailsDivider, DETAILS_SIZE, (width) => settings_change((c) => (c.ui.details_width = width)));
}

/** Puts the calendar list in the sidebar or in the right pane (`[ui] calendars_side`). */
function placeCalendars(cfg: Config): void {
  const list = $("calendars-scroll");
  const right = cfg.ui.calendars_side === "right";
  if (right && list.parentElement !== els.details) els.details.insertBefore(list, $("details-body"));
  else if (!right && list.parentElement !== els.sidebar) els.sidebar.insertBefore(list, $("weather"));
  document.body.classList.toggle("cal-right", right);
}

/** Scroll bars that always show and take room (the macOS setting, or a mouse) are drawn slim
 *  and in the theme's colors, so they don't crowd the side panes. */
function detectScrollbars(): void {
  const probe = el("div");
  probe.style.cssText = "position:absolute;top:-99px;width:50px;height:50px;overflow:scroll";
  document.body.append(probe);
  document.documentElement.classList.toggle("classic-scrollbars", probe.offsetWidth > probe.clientWidth);
  probe.remove();
}

// ---- config ----

function applyConfig(cfg: Config, previous: Config | null): void {
  state.cfg = cfg;
  setLanguage(cfg.ui.language);
  applyPrefs(cfg);
  const root = document.documentElement;
  // Before the grid is first drawn there is nothing to fit; drawing it does that then.
  timeGrid.fitHours();
  root.style.setProperty("--text-sidebar", String(cfg.ui.sidebar_text_size / 100));
  root.style.setProperty("--text-calendar", String(cfg.ui.calendar_text_size / 100));
  root.style.setProperty("--event-fill", `${cfg.view.event_fill}%`);
  root.style.setProperty("--past-opacity", String(cfg.view.past_event_opacity / 100));
  root.classList.toggle("filled-events", cfg.view.event_fill > 0);
  root.style.setProperty("--sidebar-width", `${cfg.ui.sidebar_width}px`);
  root.style.setProperty("--details-width", `${cfg.ui.details_width}px`);
  root.dataset.today = cfg.ui.today_style;
  root.classList.toggle("translucent", cfg.ui.transparency);
  els.sidebar.hidden = !cfg.ui.sidebar_visible;
  els.divider.hidden = !cfg.ui.sidebar_visible;
  document.body.classList.toggle("no-sidebar", !cfg.ui.sidebar_visible);
  // Each pane's toggle sits in the pane; while a pane is hidden, in the title bar instead.
  $("btn-sidebar").hidden = cfg.ui.sidebar_visible;
  $("btn-details").hidden = cfg.ui.details_visible;
  els.details.hidden = !cfg.ui.details_visible;
  els.detailsDivider.hidden = !cfg.ui.details_visible;
  placeCalendars(cfg);
  if (cfg.ui.details_visible && previous && (!previous.ui.details_visible || previous.ui.show_upcoming !== cfg.ui.show_upcoming || previous.ui.group_upcoming !== cfg.ui.group_upcoming || previous.ui.upcoming_side !== cfg.ui.upcoming_side || previous.ui.show_shortcuts !== cfg.ui.show_shortcuts)) {
    refreshDetails();
  }
  refreshSideUpcoming();
  clocks.render();
  weather.update();
  if (!previous) return;
  const changed = (f: (c: Config) => unknown) => JSON.stringify(f(cfg)) !== JSON.stringify(f(previous));
  if (changed((c) => [c.ui.theme, c.ui.mode])) {
    void loadTheme(cfg.ui.theme).then(applyTheme);
  }
  if (changed((c) => [c.calendars.hidden, c.calendars.excluded, c.view.show_declined])) {
    clearCache();
    void loadAccounts();
  }
  if (changed((c) => [c.view.first_day_of_week, c.view.time_format, c.view.date_format, c.view.show_weekends, c.view.show_week_numbers, c.view.secondary_timezone, c.view.all_day_sort])) {
    clearCache();
  }
  // The week starts where the settings put it again, and the all-day lane follows its setting.
  if (changed((c) => [c.view.first_day_of_week, c.view.week_layout])) state.lead = null;
  if (changed((c) => c.view.expand_all_day)) timeGrid.resetLane();
  settings.sync();
  void render();
}

async function loadAccounts(): Promise<void> {
  try {
    state.accounts = await api.listAccounts();
  } catch (e) {
    toast(message(e));
    return;
  }
  state.calendars = new Map(state.accounts.flatMap((a) => a.calendars.map((c) => [c.id, c] as const)));
  sidebar.render();
  settings.refresh("Accounts");
}

// ---- MCP indicator (bottom left, while the server runs) ----

let mcpInfo: McpInfo | null = null;

/** Asks the backend again (the server started, stopped or a client made a request). */
async function refreshMcp(): Promise<void> {
  mcpInfo = state.cfg.mcp.enabled ? await api.mcpStatus().catch(() => null) : null;
  drawMcpIndicator();
  settings.refresh("MCP");
}

/** Redraws from what's known; also called every minute so "active" runs out. */
function drawMcpIndicator(): void {
  const b = $("mcp-indicator");
  const m = mcpInfo;
  b.hidden = !m?.running;
  if (!m?.running) return;
  const active = mcpActive(m, state.now);
  b.classList.toggle("active", active);
  const label = `MCP server running on ${m.url} · ${mcpActivityText(m, state.now)}`;
  b.title = label;
  b.setAttribute("aria-label", label);
}

// ---- update indicator (bottom of the sidebar, while a newer version is out) ----

/** A version installed by the updater, waiting for horin to restart. */
let installedUpdate: string | null = null;

/** Shows what the last update check found: a newer version (unless skipped), or one that
 *  only needs a restart. */
async function refreshUpdateIndicator(): Promise<void> {
  const b = $("update-indicator");
  let label: string | null = null;
  let title = "";
  if (installedUpdate) {
    label = "Restart";
    title = `horin ${installedUpdate} is installed. Click to restart and use it.`;
  } else {
    const s = await api.updateStatus().catch(() => null);
    if (s?.available && !s.skipped) {
      label = "Update";
      title = `horin ${s.available} is available (you have ${s.current}). Click to update.`;
    }
  }
  b.hidden = label === null;
  if (label === null) return;
  b.querySelector(".label")!.textContent = label;
  b.title = title;
  b.setAttribute("aria-label", title);
}

async function updateIndicatorClicked(): Promise<void> {
  if (installedUpdate) {
    const restart = await confirm("Restart horin?", `horin ${installedUpdate} is installed. Restart now to use it?`, "Restart");
    if (restart) await api.restartApp();
    return;
  }
  // A check by hand offers the update again, even after Later.
  await checkForUpdates();
}

// ---- onboarding (SPEC.md §4.1) ----

async function checkAccess(): Promise<boolean> {
  const info = await api.accessStatus().catch(() => null);
  if (!info) return false;
  if (info.access === "granted" && info.has_calendars) {
    if (!els.onboarding.hidden) {
      els.onboarding.hidden = true;
      void api.setCalendarMenu(true).catch(() => {});
      await loadAccounts();
      await render({ scroll: true });
    }
    return true;
  }
  showOnboarding(info.access, info.has_calendars);
  return false;
}

function showOnboarding(access: Access, hasCalendars: boolean, blocked = false): void {
  const box = el("div", "onboarding-box");
  const logo = el("img");
  logo.src = "/logo.png";
  logo.alt = "";
  logo.draggable = false;
  const buttons = el("div", "form-buttons");
  const again = el("button", "btn", "Check Again");
  again.type = "button";
  again.addEventListener("click", () => void checkAccess());
  let title: string;
  let text: string;
  let primary: HTMLButtonElement;
  if (access === "granted" && !hasCalendars) {
    title = "No calendars yet";
    text = "Add your Google or iCloud account in System Settings → Internet Accounts and turn on Calendars. horin shows them here, with no sign-in.";
    primary = el("button", "btn primary", "Open Internet Accounts…");
    primary.addEventListener("click", () => void api.openSystemSettings("accounts"));
  } else if (access === "not-determined" && blocked) {
    title = "macOS didn't show the access prompt";
    text =
      "This happens when horin is started from a terminal: macOS asks the terminal app instead, and it isn't allowed to. Open horin.app from Finder or with `npm run app`, then allow access.";
    primary = el("button", "btn primary", "Open Privacy Settings…");
    primary.addEventListener("click", () => void api.openSystemSettings("privacy"));
  } else if (access === "not-determined") {
    title = "Welcome to horin";
    text = "horin shows the calendars already set up on this Mac (Google, iCloud, Exchange) through Calendar access. Nothing leaves your Mac.";
    primary = el("button", "btn primary", "Allow Calendar Access");
    primary.addEventListener("click", async () => {
      primary.disabled = true;
      const result = await api.requestAccess().catch((e) => {
        toast(message(e));
        return null;
      });
      // Still undecided after asking: macOS refused to show its prompt at all.
      if (result === "not-determined") showOnboarding("not-determined", hasCalendars, true);
      else await checkAccess();
    });
  } else {
    title = "Calendar access is off";
    text =
      access === "write-only"
        ? "horin can only add events, not read them. Allow Full Access for horin in System Settings → Privacy & Security → Calendars."
        : "Allow horin in System Settings → Privacy & Security → Calendars, then come back.";
    primary = el("button", "btn primary", "Open Privacy Settings…");
    primary.addEventListener("click", () => void api.openSystemSettings("privacy"));
  }
  primary.type = "button";
  buttons.style.justifyContent = "center";
  // Re-checking only helps once granting access has failed; elsewhere window focus covers it.
  const accessFailed = blocked || (access !== "not-determined" && access !== "granted");
  if (accessFailed) buttons.append(again);
  buttons.append(primary);
  box.append(logo, el("h1", "", title), el("p", "", text), buttons);
  // The screen covers the titlebar: let everything but the buttons move the window.
  for (const n of [box, ...box.children]) if (n !== primary && n !== again) n.setAttribute("data-tauri-drag-region", "");
  els.onboarding.replaceChildren(box);
  els.onboarding.hidden = false;
  void api.setCalendarMenu(false).catch(() => {});
}

// ---- requests from the menu bar / MCP ----

function handleRequest(r: MainRequest): void {
  switch (r.kind) {
    case "event":
      void openEvent(r.id);
      break;
    case "date": {
      const d = parseIsoDate(r.date);
      if (d) goTo(d);
      break;
    }
    case "new":
      newEvent();
      break;
    case "settings":
      void openSettings();
      break;
  }
}

// ---- boot ----

async function boot(): Promise<void> {
  setupChrome();
  detectScrollbars();
  const b = await api.boot();
  setLocale(b.locale);
  setSystemLocale(b.locale);
  state.version = b.version;
  state.timeZone = b.time_zone;
  state.configDir = b.config_dir;
  systemAppearance = b.appearance;
  themeFile = b.theme;
  if (b.theme_error) toast(b.theme_error);
  applyConfig(b.config, null);
  applyTheme();
  const last = b.config.session.last_view;
  state.view = last === "day" || last === "week" || last === "month" || last === "year" ? last : b.config.view.default_view;
  state.anchor = startOfDay(new Date());

  const ok = b.access === "granted" ? await checkAccess() : (showOnboarding(b.access, true), false);
  if (ok) {
    await loadAccounts();
    await render({ scroll: true });
  }
  // Paint first, then make the window opaque (no flash of an empty window).
  requestAnimationFrame(() => requestAnimationFrame(() => void api.showWindow()));

  await Promise.all([
    on<string>("menu", (id) => {
      if (!handleMenu(id)) command(id);
    }),
    on<MainRequest>("main://request", handleRequest),
    on<null>("calendar://changed", () => {
      clearCache();
      void loadAccounts().then(() => render());
    }),
    on<boolean>("calendar://access", () => void checkAccess()),
    on<number>("clock://minute", (now) => {
      const before = state.now;
      state.now = now;
      if (!sameDay(before, now)) void render();
      else timeGrid.updateNow();
      clocks.render();
      weather.update();
      drawMcpIndicator();
    }),
    on<null>("mcp://status", () => void refreshMcp()),
    on<null>("mcp://activity", () => settings.refresh("MCP")),
    on<boolean>("cli://changed", (installed) => {
      cliInstalled = installed;
      settings.refresh("Terminal");
    }),
    on<string>("clock://timezone", (zone) => {
      state.timeZone = zone;
      clearCache();
      void render();
    }),
    on<Config>("config://changed", (cfg) => applyConfig(cfg, state.cfg)),
    on<"light" | "dark">("theme://changed", (appearance) => {
      systemAppearance = appearance;
      applyTheme();
    }),
    on<null>("window://focused", () => {
      detectScrollbars();
      if (!els.onboarding.hidden) void checkAccess();
    }),
    on<string>("toast", toast),
    on<string>("notice", toast),
    on<UpdateChecked>("update://checked", (c) => {
      void refreshUpdateIndicator();
      void showUpdateChecked(c).then(({ installing }) => installing.then(refreshUpdateIndicator, refreshUpdateIndicator));
    }),
    on<null>("update://status", () => {
      settings.refresh("General");
      void refreshUpdateIndicator();
    }),
    on<UpdateFailed>("update://failed", (f) => void showUpdateFailed(f)),
    on<string>("update://installed", async (version) => {
      installedUpdate = version;
      void refreshUpdateIndicator();
      const restart = await confirm("Update installed", `horin ${version} is installed. Restart now to use it?`, "Restart");
      if (restart) await api.restartApp();
    }),
  ]);
  for (const r of await api.takePending()) handleRequest(r);
  void refreshMcp();
  void refreshUpdateIndicator();
  void api.cliStatus().then((installed) => (cliInstalled = installed), () => {});

  const action = changelogStartupAction(b.config.session.last_seen_version, b.version);
  if (action !== "none") {
    await api.markChangelogSeen(b.version).catch(() => {});
    if (action === "show") void whatsNew.show(b.version);
  }
}

boot().catch((e) => {
  console.error("horin: boot failed", e);
  void api.showWindow();
  toast(message(e));
});
