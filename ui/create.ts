// The new-event sheet (SPEC.md §8.1): a modal in the middle of the window with every field in
// view. ⌘Enter (or Enter in the title) saves; Esc cancels.

import type { Draft, Repeat } from "./api";
import { AlertsEditor, defaultAlerts } from "./alerts";
import { Dropdown, type DropdownOption } from "./dropdown";
import { icons } from "./icons";
import { attachPlaces } from "./places";
import { el, state, writableCalendars } from "./state";
import { addDays, atMinutes, dateInput, datePlaceholder, formatTime, parseTime, readDateField, startOfDay, weekdayShort } from "./time";

export interface CreateHooks {
  save: (draft: Draft) => void;
  /** The sheet closed; `saving` when its event is being saved (the ghost stays until then). */
  closed: (saving: boolean) => void;
}

const DAY_MS = 86_400_000;

export class CreatePopover {
  private scrim: HTMLElement | null = null;
  private dropdowns: Dropdown[] = [];
  private alerts: AlertsEditor | null = null;
  private touched = false;
  private collect: (() => Draft | null) | null = null;
  private previousFocus: HTMLElement | null = null;

  constructor(private readonly hooks: CreateHooks) {}

  get open(): boolean {
    return this.scrim !== null;
  }

  /** `_anchor` is the ghost block in the grid; the sheet itself is always centred. */
  show(start: number, end: number, allDay: boolean, _anchor: HTMLElement | null): void {
    this.close();
    this.touched = false;
    this.previousFocus = document.activeElement as HTMLElement | null;

    const scrim = el("div", "panel-scrim create-scrim");
    const sheet = el("div", "panel create-sheet");
    sheet.setAttribute("role", "dialog");
    sheet.setAttribute("aria-modal", "true");
    sheet.setAttribute("aria-label", "New event");

    const head = el("header", "panel-head");
    const close = el("button", "icon-btn");
    close.type = "button";
    close.innerHTML = icons.close;
    close.title = "Cancel (Esc)";
    close.addEventListener("click", () => this.close());
    head.append(el("h2", "", "New Event"), close);

    const body = el("div", "panel-body create-body");
    const title = el("input", "field-title");
    title.placeholder = "Event title";
    title.spellcheck = false;

    // ---- when ----
    let duration = Math.max(5 * 60_000, end - start);
    const startDate = input("input date", dateInput(start));
    const startTime = input("input time", formatTime(start));
    const endDate = input("input date", dateInput(allDay ? end - 1 : end));
    const endTime = input("input time", formatTime(end));
    const allDayBox = el("input", "settings-switch");
    allDayBox.type = "checkbox";
    allDayBox.checked = allDay;
    const allDayLabel = el("label", "check");
    allDayLabel.append(allDayBox, "All-day");
    if (allDay) {
      // Times to fall back on when All-day is turned off.
      startTime.value = formatTime(atMinutes(new Date(start), 9 * 60));
      endTime.value = formatTime(atMinutes(new Date(start), 9 * 60 + (state.cfg.events.default_duration || 30)));
    }
    const syncAllDay = () => {
      startTime.hidden = endTime.hidden = allDayBox.checked;
    };
    syncAllDay();

    startDate.placeholder = endDate.placeholder = datePlaceholder();
    // The weekday of each date, beside its field ("Sun" before 13.12.2026).
    const startDow = el("span", "create-dow");
    const endDow = el("span", "create-dow");
    const syncDows = () => {
      startDow.textContent = dow(startDate.value);
      endDow.textContent = dow(endDate.value);
    };
    syncDows();
    startDate.addEventListener("input", syncDows);
    endDate.addEventListener("input", syncDows);
    // What is wrong with the fields, shown in place of the hint at the bottom; nothing is
    // saved while there is any.
    const HINT = "⌘↵ to save · Esc to cancel";
    const hint = el("span", "hint", HINT);
    const errors = new Map<HTMLElement, string>();
    const setError = (field: HTMLElement, error: string) => {
      if (error) errors.set(field, error);
      else errors.delete(field);
      const first = [...errors.values()][0];
      hint.textContent = first ?? HINT;
      hint.classList.toggle("error", first !== undefined);
    };
    /** The day typed into `field` in the active date format, or null (marked, explained). */
    const readDay = (field: HTMLInputElement): Date | null => {
      const r = readDateField(field.value);
      field.classList.toggle("invalid", !r.date);
      setError(field, r.error);
      return r.date;
    };

    /** The start as typed, or null (fields marked invalid). */
    const readStart = (): number | null => {
      const d = readDay(startDate);
      const m = allDayBox.checked ? 0 : parseTime(startTime.value);
      startTime.classList.toggle("invalid", m === null);
      return d && m !== null ? atMinutes(d, m) : null;
    };
    const readEnd = (): number | null => {
      const d = readDay(endDate);
      const m = allDayBox.checked ? 0 : parseTime(endTime.value);
      endTime.classList.toggle("invalid", m === null);
      if (!d || m === null) return null;
      return allDayBox.checked ? addDays(startOfDay(d), 1).getTime() : atMinutes(d, m);
    };
    // Moving the start keeps the duration; moving the end changes it.
    const startChanged = () => {
      const s = readStart();
      if (s === null) return;
      startDate.value = dateInput(s);
      if (!allDayBox.checked) startTime.value = formatTime(s);
      const e = s + duration;
      endDate.value = dateInput(allDayBox.checked ? Math.max(s, e - DAY_MS) : e);
      if (!allDayBox.checked) endTime.value = formatTime(e);
      syncDows();
    };
    const endChanged = () => {
      const s = readStart();
      const e = readEnd();
      if (e === null) return;
      endDate.value = dateInput(allDayBox.checked ? e - 1 : e);
      if (!allDayBox.checked) endTime.value = formatTime(e);
      if (s !== null && e > s) duration = e - s;
      syncDows();
    };
    startDate.addEventListener("change", startChanged);
    startTime.addEventListener("change", startChanged);
    endDate.addEventListener("change", endChanged);
    endTime.addEventListener("change", endChanged);
    allDayBox.addEventListener("change", () => {
      syncAllDay();
      alerts.setAllDay(allDayBox.checked);
      const s = readStart();
      const e = readEnd();
      if (s !== null && e !== null) duration = Math.max(allDayBox.checked ? DAY_MS : 5 * 60_000, e - s);
    });

    const startRow = el("div", "create-inline");
    startRow.append(startDow, startDate, startTime, allDayLabel);
    const endRow = el("div", "create-inline");
    endRow.append(endDow, endDate, endTime);

    // ---- calendar ----
    const cals = writableCalendars();
    const configured = state.cfg.calendars.default;
    const defaultId = configured && cals.some((c) => c.id === configured) ? configured : (cals[0]?.id ?? "");
    const calendar = this.dropdown(
      cals.map((c) => [c.id, c.title, c.account]),
      defaultId,
      (id) => setCalColor(id),
    );
    // The calendar's color dot sits inside the dropdown, before its name.
    calendar.el.classList.add("with-dot");
    const setCalColor = (id: string) =>
      calendar.el.style.setProperty("--cal", state.calendars.get(id)?.color ?? "var(--text-muted)");
    setCalColor(defaultId);

    // ---- details ----
    const location = input("input grow", "");
    location.placeholder = "Add location";
    attachPlaces(location);
    const url = input("input grow", "");
    url.placeholder = "Add URL or meeting link";
    const notes = el("textarea", "input grow");
    notes.placeholder = "Add notes";
    notes.rows = 4;
    const defaultAlert = state.cfg.events.default_alert;
    const alerts = new AlertsEditor(defaultAlerts(defaultAlert, allDay), allDay, defaultAlert, () => (this.touched = true));
    this.alerts = alerts;
    const until = input("input date", "");
    until.placeholder = "No end date";
    until.hidden = true;
    const repeat = this.dropdown(
      [
        ["never", "Never"],
        ["daily", "Daily"],
        ["weekdays", "Every weekday"],
        ["weekly", `Weekly on ${weekdayShort(new Date(start))}`],
        ["biweekly", `Every 2 weeks on ${weekdayShort(new Date(start))}`],
        ["monthly", "Monthly"],
        ["yearly", "Yearly"],
      ],
      "never",
      (v) => (until.hidden = v === "never"),
    );
    const repeatField = el("div", "create-inline");
    repeatField.append(repeat.el, until);
    const availability = this.dropdown(
      [
        ["busy", "Busy"],
        ["free", "Free"],
      ],
      "busy",
    );

    const grid = el("div", "create-grid");
    const field = (label: string, icon: string, control: HTMLElement) => {
      const l = el("label", "create-label");
      l.innerHTML = icon;
      l.append(label);
      grid.append(l, control);
    };
    field("Starts", icons.clock, startRow);
    field("Ends", icons.clock, endRow);
    field("Calendar", icons.calendar, calendar.el);
    field("Location", icons.pin, location);
    field("URL", icons.link, url);
    field("Alerts", icons.bell, alerts.el);
    field("Repeat", icons.repeat, repeatField);
    field("Show as", icons.free, availability.el);
    field("Notes", icons.notes, notes);
    body.append(title, grid);

    const foot = el("div", "form-buttons create-foot");
    foot.append(hint);
    const cancel = el("button", "btn", "Cancel");
    cancel.type = "button";
    cancel.addEventListener("click", () => this.close());
    const save = el("button", "btn primary", "Save");
    save.type = "button";
    save.addEventListener("click", () => this.finish());
    foot.append(cancel, save);

    sheet.append(head, body, foot);
    scrim.append(sheet);
    scrim.addEventListener("input", () => (this.touched = true));
    // A click beside the sheet cancels only an untouched event, so typed text isn't lost.
    scrim.addEventListener("mousedown", (e) => {
      if (e.target === scrim && !this.touched) this.close();
    });
    scrim.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        this.close();
      } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey || e.target === title)) {
        e.preventDefault();
        this.finish();
      }
    });

    this.collect = () => {
      const s = readStart();
      const e = readEnd();
      if (s === null || e === null) return null;
      if (e <= s) {
        endDate.classList.add("invalid");
        endTime.classList.add("invalid");
        setError(endDate, "The event must end after it starts.");
        return null;
      }
      const freq = repeat.value as Repeat["freq"];
      let untilDay: Date | null = null;
      if (freq !== "never" && until.value.trim()) {
        untilDay = readDay(until);
        if (!untilDay) return null;
        // The series' last day can't precede its first.
        if (untilDay.getTime() < startOfDay(s).getTime()) {
          until.classList.add("invalid");
          setError(until, "The repeat can't end before the event starts.");
          return null;
        }
      }
      until.classList.remove("invalid");
      setError(until, "");
      return {
        title: title.value.trim(),
        start: s,
        end: e,
        all_day: allDayBox.checked,
        calendar_id: calendar.value || null,
        location: location.value.trim(),
        url: url.value.trim(),
        notes: notes.value,
        alerts: alerts.value,
        repeat: freq === "never" ? null : { freq, until: untilDay ? addDays(untilDay, 1).getTime() - 1 : null },
        availability: availability.value as "busy" | "free",
      };
    };

    document.body.append(scrim);
    this.scrim = scrim;
    title.focus();
  }

  private dropdown(options: DropdownOption[], value: string, change: (v: string) => void = () => {}): Dropdown {
    const d = new Dropdown(options, (v) => {
      this.touched = true;
      change(v);
    });
    d.el.classList.add("grow");
    if (value) d.value = value;
    this.dropdowns.push(d);
    return d;
  }

  /** Saves the event when the fields are valid. */
  finish(): void {
    if (!this.scrim) return;
    const draft = this.collect?.();
    if (!draft) return;
    this.close(true);
    this.hooks.save(draft);
  }

  close(saving = false): void {
    if (!this.scrim) return;
    for (const d of this.dropdowns) d.hide();
    this.dropdowns = [];
    this.alerts?.hide();
    this.alerts = null;
    this.scrim.remove();
    this.scrim = null;
    this.collect = null;
    this.previousFocus?.focus?.();
    this.hooks.closed(saving);
  }
}

/** The weekday of the date typed into a date field; empty while it isn't a date. */
function dow(value: string): string {
  const day = readDateField(value).date;
  return day ? weekdayShort(day) : "";
}

function input(className: string, value: string): HTMLInputElement {
  const i = el("input", className);
  i.value = value;
  i.spellcheck = false;
  return i;
}
