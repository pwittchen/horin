// Event alerts (SPEC.md §8.1): the list editor used by the new-event sheet and the details pane.
// An alert is minutes before the start; all-day events count from midnight, so "on the day at
// 9:00" is −540 and "1 day before at 9:00" is 900.

import { Dropdown, type DropdownOption } from "./dropdown";
import { icons } from "./icons";
import { el } from "./state";
import { formatTime } from "./time";

/** At most this many alerts per event. */
export const MAX_ALERTS = 5;

/** Presets for timed events (also the "Default alert" choices in Settings, with None). */
export const TIMED_ALERTS: DropdownOption[] = [
  ["0", "At time of event"],
  ["5", "5 minutes before"],
  ["10", "10 minutes before"],
  ["15", "15 minutes before"],
  ["30", "30 minutes before"],
  ["60", "1 hour before"],
  ["120", "2 hours before"],
  ["1440", "1 day before"],
  ["2880", "2 days before"],
  ["10080", "1 week before"],
];

/** Presets for all-day events, at 9:00. */
export const ALL_DAY_ALERTS: DropdownOption[] = [-540, 900, 2340, 9540].map((m) => [String(m), alertLabel(m, true)]);

/** The "Default alert" choices in Settings. */
export const DEFAULT_ALERT_CHOICES: DropdownOption[] = [["-1", "None"], ...TIMED_ALERTS];

/** The default alert of a new event: `[ui] default_alert` for timed, 9:00 on the day for all-day. */
export function defaultAlerts(defaultAlert: number, allDay: boolean): number[] {
  if (defaultAlert < 0) return [];
  return [allDay ? -540 : defaultAlert];
}

/** "At time of event", "10 min before", "1 h before", "1 day before"; all-day: "On the day at 9:00". */
export function alertLabel(minutes: number, allDay = false): string {
  if (allDay) {
    // Midnight of the event's first day, minus `minutes`.
    const days = Math.max(0, Math.ceil(minutes / 1440));
    const at = formatTime(new Date(2000, 0, 1, 0, days * 1440 - minutes).getTime());
    if (days === 0) return `On the day at ${at}`;
    if (days % 7 === 0) return `${days / 7} week${days === 7 ? "" : "s"} before at ${at}`;
    return `${days} day${days === 1 ? "" : "s"} before at ${at}`;
  }
  if (minutes === 0) return "At time of event";
  if (minutes < 0) return `${-minutes} min after start`;
  if (minutes % 10080 === 0) return `${minutes / 10080} week${minutes === 10080 ? "" : "s"} before`;
  if (minutes % 1440 === 0) return `${minutes / 1440} day${minutes === 1440 ? "" : "s"} before`;
  if (minutes % 60 === 0) return `${minutes / 60} h before`;
  return `${minutes} min before`;
}

/** The first preset not yet in `alerts`, for "Add alert". */
export function nextAlert(alerts: number[], allDay: boolean, defaultAlert: number): number {
  const presets = (allDay ? ALL_DAY_ALERTS : TIMED_ALERTS).map(([v]) => Number(v));
  const first = defaultAlerts(defaultAlert, allDay)[0];
  const order = first === undefined ? presets : [first, ...presets];
  return order.find((m) => !alerts.includes(m)) ?? presets[presets.length - 1];
}

/**
 * Rows of alert dropdowns, each with ×, and "Add alert" under them. `change` gets the whole
 * list, sorted, after every edit.
 */
export class AlertsEditor {
  readonly el = el("div", "alerts");
  private dropdowns: Dropdown[] = [];

  constructor(
    private alerts: number[],
    private allDay: boolean,
    private readonly defaultAlert: number,
    private readonly change: (alerts: number[]) => void,
  ) {
    this.render();
  }

  get value(): number[] {
    return [...this.alerts];
  }

  /** Switches presets (and resets the list to the default) when All-day is toggled. */
  setAllDay(allDay: boolean): void {
    if (allDay === this.allDay) return;
    this.allDay = allDay;
    const had = this.alerts.length;
    this.alerts = had ? defaultAlerts(Math.max(0, this.defaultAlert), allDay) : [];
    this.render();
    this.change(this.value);
  }

  /** Closes any open list (the sheet or pane is going away). */
  hide(): void {
    for (const d of this.dropdowns) d.hide();
  }

  private set(alerts: number[]): void {
    this.alerts = [...new Set(alerts)].sort((a, b) => a - b);
    this.render();
    this.change(this.value);
  }

  private render(): void {
    this.hide();
    this.dropdowns = [];
    const presets = this.allDay ? ALL_DAY_ALERTS : TIMED_ALERTS;
    const rows = this.alerts.map((m, i) => {
      const row = el("div", "alert-row");
      // A custom value (set in another app) stays pickable alongside the presets.
      const options = presets.some(([v]) => Number(v) === m) ? presets : [[String(m), alertLabel(m, this.allDay)] as DropdownOption, ...presets];
      const dd = new Dropdown(
        options.filter(([v]) => Number(v) === m || !this.alerts.includes(Number(v))),
        (v) => this.set(this.alerts.map((x, j) => (j === i ? Number(v) : x))),
      );
      dd.el.classList.add("grow");
      dd.value = String(m);
      this.dropdowns.push(dd);
      const remove = el("button", "icon-btn alert-remove");
      remove.type = "button";
      remove.innerHTML = icons.close;
      remove.title = "Remove alert";
      remove.setAttribute("aria-label", `Remove alert ${alertLabel(m, this.allDay)}`);
      remove.addEventListener("click", () => this.set(this.alerts.filter((_, j) => j !== i)));
      row.append(dd.el, remove);
      return row;
    });
    const add = el("button", "alert-add");
    add.type = "button";
    add.innerHTML = icons.plus;
    add.append("Add alert");
    add.hidden = this.alerts.length >= MAX_ALERTS;
    add.addEventListener("click", () => {
      const m = nextAlert(this.alerts, this.allDay, this.defaultAlert);
      this.set([...this.alerts, m]);
      // Focus the new row's dropdown, so the keyboard can change it at once.
      this.dropdowns[this.alerts.indexOf(m)]?.el.focus();
    });
    this.el.replaceChildren(...rows, add);
  }
}
