// The details panel (SPEC.md §6.5): the selected event's fields, edited inline when writable.
// Each field saves on blur or Enter.

import { type CalEvent, type Patch } from "./api";
import { AlertsEditor, alertLabel } from "./alerts";

export { alertLabel };
import { Dropdown } from "./dropdown";
import { googleCalendarUrl } from "./google";
import { icons, statusIcon } from "./icons";
import { attachPlaces } from "./places";
import { el, state, writableCalendars } from "./state";
import { atMinutes, dateInput, datePlaceholder, formatTime, whenLines, parseTime, readDateField, startOfDay } from "./time";

export interface DetailsHooks {
  /** What the pane shows with no event: up next, shortcuts. */
  idle: () => HTMLElement[];
  update: (e: CalEvent, patch: Patch) => Promise<void>;
  join: (url: string) => void;
  openUrl: (url: string) => void;
  openLocation: (location: string) => void;
  duplicate: (e: CalEvent) => void;
  remove: (e: CalEvent) => void;
}

/** Attendees shown before "+N more". */
const ATTENDEES_SHOWN = 8;

export class Details {
  private event: CalEvent | null = null;
  private allAttendees = false;

  constructor(
    private readonly root: HTMLElement,
    private readonly hooks: DetailsHooks,
  ) {}

  /** Whether an event is shown (rather than the idle view). */
  get open(): boolean {
    return this.event !== null;
  }

  get id(): string | null {
    return this.open ? (this.event?.id ?? null) : null;
  }

  /** Whether a field in the panel has focus (keys go to it, not to the grid). */
  get editing(): boolean {
    return this.root.contains(document.activeElement) && document.activeElement !== this.root;
  }

  show(e: CalEvent): void {
    if (this.event?.id !== e.id) this.allAttendees = false;
    // A field being edited keeps its text when the event refreshes underneath.
    if (this.editing && this.event?.id === e.id) {
      this.event = e;
      return;
    }
    this.event = e;
    this.root.replaceChildren(...this.content(e));
    const title = this.root.querySelector<HTMLTextAreaElement>("textarea.d-title");
    if (title) autosize(title);
  }

  /** Shows the idle view instead of an event. */
  hide(): void {
    this.event = null;
    const scroll = el("div", "details-scroll");
    scroll.append(...this.hooks.idle());
    this.root.replaceChildren(scroll);
  }

  private content(e: CalEvent): HTMLElement[] {
    const scroll = el("div", "details-scroll");

    scroll.append(this.title(e), this.when(e));
    if (e.repeat_summary) scroll.append(row(icons.repeat, text(e.repeat_summary)));
    scroll.append(this.calendar(e));
    if (e.conference) {
      const join = el("button", "btn primary join", "Join");
      join.type = "button";
      join.title = "Join (⌘J)";
      join.prepend(svg(icons.video));
      join.addEventListener("click", () => this.hooks.join(e.conference!));
      scroll.append(join);
    }
    scroll.append(...this.textField(e, "location", icons.pin, "Add location", (v) => this.hooks.openLocation(v)));
    scroll.append(...this.textField(e, "url", icons.link, "Add URL", (v) => this.hooks.openUrl(v)));
    if (e.attendees.length || e.organizer) scroll.append(this.attendees(e));
    scroll.append(...this.alerts(e));
    scroll.append(...this.notes(e));

    const foot = el("div", "details-foot");
    const cal = state.calendars.get(e.calendar_id);
    const account = state.accounts.find((a) => a.id === cal?.account_id);
    const google = googleCalendarUrl(e, account, cal?.title ?? e.calendar);
    if (google) {
      const open = el("button", "btn details-google", "Open in Google Calendar");
      open.type = "button";
      open.prepend(svg(icons.external));
      open.title = google;
      open.addEventListener("click", () => this.hooks.openUrl(google));
      foot.append(open);
    }
    const dup = el("button", "btn", "Duplicate");
    dup.type = "button";
    dup.addEventListener("click", () => this.hooks.duplicate(e));
    foot.append(dup);
    if (e.writable) {
      const del = el("button", "btn danger", "Delete");
      del.type = "button";
      del.addEventListener("click", () => this.hooks.remove(e));
      foot.append(del);
    }
    return [scroll, foot];
  }

  private title(e: CalEvent): HTMLElement {
    const cls = ["d-title"];
    if (e.status === "cancelled") cls.push("cancelled");
    if (e.my_status === "declined") cls.push("declined");
    if (!e.writable) {
      const h = el("div", cls.join(" "), e.title || "(No title)");
      return h;
    }
    const t = el("textarea", cls.join(" "));
    t.rows = 1;
    t.value = e.title;
    t.placeholder = "(No title)";
    t.spellcheck = false;
    t.addEventListener("input", () => autosize(t));
    t.addEventListener("keydown", (k) => {
      if (k.key === "Enter") {
        k.preventDefault();
        t.blur();
      } else if (k.key === "Escape") {
        k.preventDefault();
        k.stopPropagation();
        t.value = e.title;
        t.blur();
      }
    });
    t.addEventListener("blur", () => {
      const v = t.value.trim();
      if (this.event && v !== this.event.title) void this.hooks.update(this.event, { title: v });
    });
    return t;
  }

  private when(e: CalEvent): HTMLElement {
    const body = el("div", "d-body");
    const [dates, hours] = whenLines(e);
    body.append(el("div", "d-when", dates), el("div", "d-when d-hours", hours));
    if (e.time_zone && e.time_zone !== state.timeZone && !e.all_day) {
      body.append(el("div", "d-muted", e.time_zone));
    }
    if (e.writable) {
      const edit = el("div", "d-edit-times");
      const date = input("input date", dateInput(e.start));
      date.placeholder = datePlaceholder();
      const dateError = el("div", "field-error");
      dateError.setAttribute("role", "alert");
      dateError.hidden = true;
      const start = input("input time", e.all_day ? "" : formatTime(e.start));
      const end = input("input time", e.all_day ? "" : formatTime(e.end));
      const allDay = el("label", "check");
      const box = el("input");
      box.type = "checkbox";
      box.className = "settings-switch";
      box.checked = e.all_day;
      allDay.append(box, "All-day");

      const commit = () => {
        const cur = this.event;
        if (!cur) return;
        // Only a date in the active format is saved; anything else is explained and kept out.
        const typed = readDateField(date.value);
        date.classList.toggle("invalid", !typed.date);
        dateError.textContent = typed.error;
        dateError.hidden = !typed.error;
        if (!typed.date) return;
        const day = typed.date;
        if (box.checked) {
          const days = Math.max(1, Math.round((startOfDay(cur.end - 1).getTime() - startOfDay(cur.start).getTime()) / 86_400_000) + 1);
          const s = startOfDay(day).getTime();
          const en = new Date(s);
          en.setDate(en.getDate() + (cur.all_day ? days : 1));
          const patch: Patch = { start: s, end: en.getTime() };
          if (!cur.all_day) patch.all_day = true;
          if (s !== cur.start || en.getTime() !== cur.end || patch.all_day) void this.hooks.update(cur, patch);
          return;
        }
        const typedStart = parseTime(start.value);
        const typedEnd = parseTime(end.value);
        // An all-day event turning timed may leave the times blank; typed garbage isn't saved.
        const badStart = typedStart === null && !(cur.all_day && !start.value.trim());
        const badEnd = typedEnd === null && !(cur.all_day && !end.value.trim());
        start.classList.toggle("invalid", badStart);
        end.classList.toggle("invalid", badEnd);
        if (badStart || badEnd) return;
        const sm = typedStart ?? 9 * 60;
        let em = typedEnd ?? sm + (state.cfg.events.default_duration || 30);
        // An end at or before the start runs past midnight.
        if (em <= sm) em += 24 * 60;
        const s = atMinutes(day, sm);
        const en = atMinutes(day, em);
        const patch: Patch = { start: s, end: en };
        if (cur.all_day) patch.all_day = false;
        if (s !== cur.start || en !== cur.end || cur.all_day) void this.hooks.update(cur, patch);
      };
      for (const i of [date, start, end]) {
        i.addEventListener("keydown", (k) => {
          if (k.key === "Enter") i.blur();
        });
        i.addEventListener("change", commit);
      }
      box.addEventListener("change", () => {
        timeRow.hidden = box.checked;
        if (!box.checked && !start.value) {
          start.value = formatTime(atMinutes(new Date(), 9 * 60));
          end.value = formatTime(atMinutes(new Date(), 9 * 60 + (state.cfg.events.default_duration || 30)));
        }
        commit();
      });
      const dateRow = el("div", "d-edit-row");
      dateRow.append(el("span", "d-edit-label", "Date"), date);
      const allDayRow = el("div", "d-edit-row");
      allDayRow.append(el("span", "d-edit-label"), allDay);
      // From over To, each under the date.
      const timeRow = el("div", "d-edit-times");
      const fromRow = el("div", "d-edit-row");
      fromRow.append(el("span", "d-edit-label", "From"), start);
      const toRow = el("div", "d-edit-row");
      toRow.append(el("span", "d-edit-label", "To"), end);
      timeRow.append(fromRow, toRow);
      timeRow.hidden = e.all_day;
      edit.append(dateRow, dateError, timeRow, allDayRow);
      body.append(edit);
    }
    const r = el("div", "d-row");
    r.append(svg(icons.clock), body);
    return r;
  }

  /** The event's alerts: an editor when writable, else a line (none when there are none). */
  private alerts(e: CalEvent): HTMLElement[] {
    if (!e.writable) {
      if (!e.alarms.length) return [];
      return [row(icons.bell, text(e.alarms.map((m) => alertLabel(m, e.all_day)).join(", ")))];
    }
    const editor = new AlertsEditor([...e.alarms].sort((a, b) => a - b), e.all_day, state.cfg.events.default_alert, (alerts) => {
      if (this.event && JSON.stringify(alerts) !== JSON.stringify([...this.event.alarms].sort((a, b) => a - b))) {
        void this.hooks.update(this.event, { alerts });
      }
    });
    const body = el("div", "d-body");
    body.append(editor.el);
    return [row(icons.bell, body)];
  }

  private calendar(e: CalEvent): HTMLElement {
    const body = el("div", "d-body");
    const cals = writableCalendars();
    if (e.writable && cals.length > 1) {
      const options: [string, string, string?][] = cals.map((c) => [c.id, c.title, c.account]);
      const dd = new Dropdown(options, (id) => {
        if (this.event && id !== this.event.calendar_id) void this.hooks.update(this.event, { calendar_id: id });
      });
      dd.el.classList.add("grow", "with-dot");
      dd.el.style.setProperty("--cal", e.color);
      dd.value = e.calendar_id;
      body.append(dd.el);
    } else {
      body.append(e.calendar);
    }
    const r = el("div", "d-row");
    r.style.setProperty("--cal", e.color);
    if (body.querySelector(".with-dot")) {
      // The dot is inside the dropdown; the row leads with the calendar icon like the others.
      r.append(svg(icons.calendar), body);
    } else {
      const icon = el("span", "d-icon");
      icon.innerHTML = `<span class="d-dot" style="margin:4px 4px 0"></span>`;
      r.append(icon, body);
    }
    return r;
  }

  private textField(e: CalEvent, key: "location" | "url", icon: string, placeholder: string, open: (v: string) => void): HTMLElement[] {
    const value = e[key];
    if (!e.writable) {
      if (!value) return [];
      const a = el("span", "d-link", value);
      a.addEventListener("click", () => open(value));
      return [row(icon, a)];
    }
    const body = el("div", "d-body");
    const i = el("input", "d-input");
    i.value = value;
    i.placeholder = placeholder;
    i.spellcheck = false;
    // Before the handlers below, so its keys (Enter, Esc) work its list first.
    if (key === "location") attachPlaces(i, () => i.blur());
    i.addEventListener("keydown", (k) => {
      if (k.key === "Enter") i.blur();
      if (k.key === "Escape") {
        k.stopPropagation();
        i.value = this.event?.[key] ?? "";
        i.blur();
      }
    });
    i.addEventListener("blur", () => {
      const v = i.value.trim();
      if (this.event && v !== this.event[key]) void this.hooks.update(this.event, { [key]: v });
    });
    body.append(i);
    if (value) {
      const a = el("span", "d-link d-muted", key === "location" ? "Open in Maps" : "Open");
      a.addEventListener("click", () => open(i.value.trim() || value));
      body.append(a);
    }
    return [row(icon, body)];
  }

  private attendees(e: CalEvent): HTMLElement {
    const body = el("div", "d-body");
    const people = [...(e.organizer ? [{ ...e.organizer, role: "organizer" }] : []), ...e.attendees.filter((a) => !e.organizer || a.email !== e.organizer.email)];
    const going = people.filter((p) => p.status === "accepted").length;
    body.append(el("div", "d-muted", `${people.length} guest${people.length === 1 ? "" : "s"}${going ? ` · ${going} yes` : ""}`));
    const shown = this.allAttendees ? people : people.slice(0, ATTENDEES_SHOWN);
    for (const p of shown) {
      const a = el("div", "attendee");
      a.append(el("span", "avatar", initials(p.name || p.email)));
      const who = el("span", "who", p.name || p.email);
      who.title = p.email;
      if (p.me) who.append(el("span", "role", " (you)"));
      a.append(who);
      if (p.role === "organizer") a.append(el("span", "role", "organizer"));
      const st = el("span", `st ${p.status}`);
      st.innerHTML = statusIcon(p.status);
      st.title = p.status;
      a.append(st);
      body.append(a);
    }
    if (people.length > shown.length) {
      const more = el("button", "more", `+${people.length - shown.length} more`);
      more.type = "button";
      more.addEventListener("click", () => {
        this.allAttendees = true;
        if (this.event) this.root.replaceChildren(...this.content(this.event));
      });
      body.append(more);
    }
    if (e.has_guests && e.writable && e.i_organize) {
      body.append(el("div", "invite-note", "Guests won't get an update email from horin. Changes sync through your account."));
    }
    const r = el("div", "d-row");
    r.append(svg(icons.people), body);
    return r;
  }

  private notes(e: CalEvent): HTMLElement[] {
    if (!e.writable) return e.notes.trim() ? [row(icons.notes, linkify(e.notes, this.hooks.openUrl))] : [];
    const t = el("textarea", "d-input");
    t.value = e.notes;
    t.placeholder = "Add notes";
    t.rows = Math.min(10, Math.max(3, e.notes.split("\n").length));
    t.addEventListener("keydown", (k) => {
      if (k.key === "Enter" && (k.metaKey || k.ctrlKey)) t.blur();
      if (k.key === "Escape") {
        k.stopPropagation();
        t.value = this.event?.notes ?? "";
        t.blur();
      }
    });
    t.addEventListener("blur", () => {
      if (this.event && t.value !== this.event.notes) void this.hooks.update(this.event, { notes: t.value });
    });
    const body = el("div", "d-body");
    body.append(t);
    // Links in the notes stay clickable while the notes are editable.
    const links = e.notes.match(URL_RE) ?? [];
    for (const href of new Set(links).values()) {
      const a = el("div", "d-link d-muted", href);
      a.addEventListener("click", () => this.hooks.openUrl(href));
      body.append(a);
    }
    return [row(icons.notes, body)];
  }
}

const URL_RE = /\bhttps?:\/\/[^\s<>"')\]]+/g;

/** Plain text with its http(s) links clickable. */
export function linkify(textValue: string, open: (url: string) => void): HTMLElement {
  const body = el("div", "d-body d-notes");
  let last = 0;
  for (const m of textValue.matchAll(URL_RE)) {
    body.append(textValue.slice(last, m.index));
    const a = el("span", "d-link", m[0]);
    a.addEventListener("click", () => open(m[0]));
    body.append(a);
    last = m.index! + m[0].length;
  }
  body.append(textValue.slice(last));
  return body;
}

export function initials(name: string): string {
  const words = name.replace(/@.*/, "").split(/[\s._-]+/).filter(Boolean);
  if (!words.length) return "?";
  return (words.length === 1 ? words[0].slice(0, 2) : words[0][0] + words[words.length - 1][0]).toUpperCase();
}


function row(icon: string, body: HTMLElement): HTMLElement {
  const r = el("div", "d-row");
  if (!body.classList.contains("d-body")) {
    const wrap = el("div", "d-body");
    wrap.append(body);
    body = wrap;
  }
  r.append(svg(icon), body);
  return r;
}

function text(value: string): HTMLElement {
  return el("span", "", value);
}

function svg(markup: string): Element {
  const t = document.createElement("template");
  t.innerHTML = markup;
  return t.content.firstElementChild!;
}

function input(className: string, value: string): HTMLInputElement {
  const i = el("input", className);
  i.value = value;
  i.spellcheck = false;
  return i;
}

function autosize(t: HTMLTextAreaElement): void {
  t.style.height = "auto";
  t.style.height = `${t.scrollHeight}px`;
}
