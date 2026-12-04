// World clocks in the sidebar (SPEC.md §5.2): time zones the user adds by hand, each with its
// current time and its difference from local time. Saved as `[ui] time_zones`: each entry is an
// IANA zone ("Asia/Tokyo") or, for a city without its own zone, "City=Zone"
// ("San Francisco=America/Los_Angeles").

import { showMenu } from "./context";
import { icons } from "./icons";
import { el, state } from "./state";
import { prefs } from "./time";

export interface ClocksHooks {
  save: (zones: string[]) => void;
}

const MAX_SUGGESTIONS = 8;
const MINUTE = 60_000;

/** Every IANA zone the engine knows, plus UTC. */
let allZones: string[] | null = null;
function zones(): string[] {
  if (!allZones) {
    const intl = Intl as unknown as { supportedValuesOf?: (key: string) => string[] };
    const list = intl.supportedValuesOf?.("timeZone") ?? [];
    allZones = list.includes("UTC") ? list : ["UTC", ...list];
  }
  return allZones;
}

/** Well-known cities that share another city's IANA zone, so search finds them by name. */
const CITY_ALIASES: Record<string, string> = {
  "San Francisco": "America/Los_Angeles",
  "San Jose": "America/Los_Angeles",
  Seattle: "America/Los_Angeles",
  Portland: "America/Los_Angeles",
  "San Diego": "America/Los_Angeles",
  "Las Vegas": "America/Los_Angeles",
  Vancouver: "America/Vancouver",
  Phoenix: "America/Phoenix",
  Dallas: "America/Chicago",
  Houston: "America/Chicago",
  Austin: "America/Chicago",
  Minneapolis: "America/Chicago",
  Boston: "America/New_York",
  Washington: "America/New_York",
  Philadelphia: "America/New_York",
  Atlanta: "America/New_York",
  Miami: "America/New_York",
  Montreal: "America/Toronto",
  "Rio de Janeiro": "America/Sao_Paulo",
  Munich: "Europe/Berlin",
  Frankfurt: "Europe/Berlin",
  Hamburg: "Europe/Berlin",
  Cologne: "Europe/Berlin",
  Barcelona: "Europe/Madrid",
  Milan: "Europe/Rome",
  Geneva: "Europe/Zurich",
  Kraków: "Europe/Warsaw",
  Gdańsk: "Europe/Warsaw",
  Wrocław: "Europe/Warsaw",
  Poznań: "Europe/Warsaw",
  Manchester: "Europe/London",
  Edinburgh: "Europe/London",
  "Abu Dhabi": "Asia/Dubai",
  Mumbai: "Asia/Kolkata",
  Delhi: "Asia/Kolkata",
  "New Delhi": "Asia/Kolkata",
  Bangalore: "Asia/Kolkata",
  Beijing: "Asia/Shanghai",
  Shenzhen: "Asia/Shanghai",
  Osaka: "Asia/Tokyo",
  Kyoto: "Asia/Tokyo",
  Canberra: "Australia/Sydney",
};

/** The IANA zone of a saved entry: "San Francisco=America/Los_Angeles" → "America/Los_Angeles". */
export function zoneOf(entry: string): string {
  const i = entry.indexOf("=");
  return i < 0 ? entry : entry.slice(i + 1);
}

/** The city shown for an entry: its own name, else the zone's: "America/Argentina/Buenos_Aires" → "Buenos Aires". */
export function cityName(entry: string): string {
  const i = entry.indexOf("=");
  if (i >= 0) return entry.slice(0, i);
  return (entry.split("/").pop() ?? entry).replace(/_/g, " ");
}

/** "America/Argentina/Buenos_Aires" → "America · Argentina"; an alias shows its zone's city too. */
function regionName(entry: string): string {
  const zone = zoneOf(entry);
  const parts = zone === entry ? zone.split("/").slice(0, -1) : zone.split("/");
  return parts.join(" · ").replace(/_/g, " ");
}

/** Whether an entry names a time zone the engine accepts. */
export function validZone(entry: string): boolean {
  const zone = zoneOf(entry);
  if (!zone) return false;
  try {
    new Intl.DateTimeFormat("en-US", { timeZone: zone });
    return true;
  } catch {
    return false;
  }
}

/** The wall-clock fields of `ms` in `zone` (an entry: a zone or "City=Zone"). */
function wallClock(ms: number, entry: string): { y: number; mo: number; d: number; h: number; mi: number } {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: zoneOf(entry),
    hourCycle: "h23",
    year: "numeric",
    month: "numeric",
    day: "numeric",
    hour: "numeric",
    minute: "numeric",
  }).formatToParts(ms);
  const get = (type: string) => Number(parts.find((p) => p.type === type)?.value ?? 0);
  return { y: get("year"), mo: get("month"), d: get("day"), h: get("hour") % 24, mi: get("minute") };
}

/** Minutes `zone` is ahead of local time at `ms` (negative when behind). */
export function offsetFromLocal(ms: number, zone: string): number {
  const w = wallClock(ms, zone);
  const there = Date.UTC(w.y, w.mo - 1, w.d, w.h, w.mi);
  const l = new Date(ms);
  const here = Date.UTC(l.getFullYear(), l.getMonth(), l.getDate(), l.getHours(), l.getMinutes());
  return Math.round((there - here) / MINUTE);
}

/** "+6h", "−3h 30m", "Same time". */
export function formatOffset(minutes: number): string {
  if (minutes === 0) return "Same time";
  const sign = minutes > 0 ? "+" : "−";
  const abs = Math.abs(minutes);
  const h = Math.floor(abs / 60);
  const m = abs % 60;
  return `${sign}${h ? `${h}h` : ""}${h && m ? " " : ""}${m ? `${m}m` : ""}`;
}

/** The time of day at `ms` in `zone`, in the user's time format. */
export function timeIn(ms: number, zone: string): string {
  const w = wallClock(ms, zone);
  const mm = String(w.mi).padStart(2, "0");
  if (!prefs.hour12) return `${String(w.h).padStart(2, "0")}:${mm}`;
  return `${w.h % 12 || 12}:${mm} ${w.h < 12 ? "AM" : "PM"}`;
}

/** Whether it's daytime (06:00–17:59) at `ms` in `zone`. Without the city's coordinates the
 *  hour stands in for sunrise and sunset. */
export function isDaytime(ms: number, zone: string): boolean {
  const h = wallClock(ms, zone).h;
  return h >= 6 && h < 18;
}

/** "Tomorrow" / "Yesterday" when the zone's date differs from the local one, else "". */
export function dayHint(ms: number, zone: string): string {
  const w = wallClock(ms, zone);
  const l = new Date(ms);
  const diff = Math.round(
    (Date.UTC(w.y, w.mo - 1, w.d) - Date.UTC(l.getFullYear(), l.getMonth(), l.getDate())) / 86_400_000,
  );
  return diff > 0 ? "Tomorrow" : diff < 0 ? "Yesterday" : "";
}

/** Entries in display order at `ms`: those at local time first, then the rest from earliest
 *  (most behind) to latest (most ahead); ties by city name. */
export function sortClocks(entries: string[], ms: number): string[] {
  const keyed = entries.map((entry) => {
    const offset = offsetFromLocal(ms, entry);
    return { entry, offset, local: offset === 0 ? 0 : 1 };
  });
  keyed.sort(
    (a, b) => a.local - b.local || a.offset - b.offset || cityName(a.entry).localeCompare(cityName(b.entry)),
  );
  return keyed.map((k) => k.entry);
}

/** Zones (and city aliases, as "City=Zone") matching `query` by city, region or full name; city prefixes first. */
export function searchZones(query: string, exclude: string[] = []): string[] {
  const q = fold(query.trim().replace(/[_\s]+/g, " "));
  if (!q) return [];
  const known = new Set(zones());
  const aliases = Object.entries(CITY_ALIASES)
    .filter(([, zone]) => known.has(zone))
    .map(([city, zone]) => `${city}=${zone}`);
  const scored: [number, string][] = [];
  for (const z of [...zones(), ...aliases]) {
    if (exclude.includes(z)) continue;
    const city = fold(cityName(z));
    // An alias matches by its own name only, so "tokyo" doesn't also list Osaka.
    const full = zoneOf(z) === z ? fold(z.replace(/_/g, " ")) : city;
    const score = city.startsWith(q) ? 0 : city.includes(q) ? 1 : full.includes(q) ? 2 : -1;
    if (score >= 0) scored.push([score, z]);
  }
  scored.sort((a, b) => a[0] - b[0] || a[1].localeCompare(b[1]));
  return scored.slice(0, MAX_SUGGESTIONS).map(([, z]) => z);
}

/** Lowercase without diacritics, so "krakow" finds "Kraków". */
function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

export class Clocks {
  private readonly list = el("div", "clock-list");
  private readonly picker = el("div", "clock-picker");
  private adding = false;

  constructor(
    private readonly root: HTMLElement,
    private readonly hooks: ClocksHooks,
  ) {
    const head = el("div", "clock-head");
    const add = el("button", "icon-btn clock-add");
    add.type = "button";
    add.innerHTML = icons.plus;
    add.title = "Add time zone";
    add.setAttribute("aria-label", "Add time zone");
    add.addEventListener("click", () => (this.adding ? this.stopAdding() : this.startAdding()));
    head.append(el("span", "", "Time zones"), add);
    this.picker.hidden = true;
    root.append(head, this.picker, this.list);
  }

  private get zones(): string[] {
    return state.cfg.ui.time_zones ?? [];
  }

  /** Redraws the clocks (each minute, and when the config changes). */
  render(): void {
    const now = state.now || Date.now();
    const rows = sortClocks(this.zones.filter(validZone), now).map((zone) => {
      const row = el("div", "clock-row");
      row.title = zoneOf(zone);
      const name = el("div", "clock-name");
      name.append(el("span", "clock-city", cityName(zone)));
      const hint = [formatOffset(offsetFromLocal(now, zone)), dayHint(now, zone)].filter(Boolean).join(" · ");
      name.append(el("span", "clock-offset", hint));
      const remove = el("button", "icon-btn clock-remove");
      remove.type = "button";
      remove.innerHTML = icons.close;
      remove.title = "Remove";
      remove.setAttribute("aria-label", `Remove ${cityName(zone)}`);
      remove.addEventListener("click", () => this.save(this.zones.filter((z) => z !== zone)));
      const day = isDaytime(now, zone);
      const phase = el("span", day ? "clock-phase day" : "clock-phase night");
      phase.innerHTML = day ? icons.sun : icons.moon;
      phase.title = day ? "Day" : "Night";
      row.append(name, phase, el("span", "clock-time tabular", timeIn(now, zone)), remove);
      row.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        showMenu([{ label: "Remove", action: () => this.save(this.zones.filter((z) => z !== zone)) }]);
      });
      return row;
    });
    this.list.replaceChildren(...rows);
    this.root.classList.toggle("empty", !rows.length && !this.adding);
  }

  startAdding(): void {
    this.adding = true;
    this.root.classList.remove("empty");
    const input = el("input", "input clock-input");
    input.placeholder = "Search city or zone";
    input.spellcheck = false;
    input.setAttribute("aria-label", "Search time zones");
    const results = el("div", "clock-results");
    results.setAttribute("role", "listbox");
    let matches: string[] = [];
    let active = 0;
    const draw = () => {
      matches = searchZones(input.value, this.zones);
      active = Math.min(active, Math.max(0, matches.length - 1));
      results.replaceChildren(
        ...matches.map((z, i) => {
          const item = el("button", i === active ? "clock-result active" : "clock-result");
          item.type = "button";
          item.setAttribute("role", "option");
          item.append(el("span", "clock-city", cityName(z)), el("span", "clock-offset", regionName(z)));
          // mousedown so the input doesn't blur (and close) first.
          item.addEventListener("mousedown", (e) => {
            e.preventDefault();
            this.add(z);
          });
          return item;
        }),
      );
      if (input.value.trim() && !matches.length) results.append(el("div", "clock-none", "No matching time zone"));
    };
    input.addEventListener("input", () => {
      active = 0;
      draw();
    });
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Escape") {
        e.preventDefault();
        this.stopAdding();
      } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        if (!matches.length) return;
        active = (active + (e.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length;
        draw();
      } else if (e.key === "Enter") {
        e.preventDefault();
        if (matches[active]) this.add(matches[active]);
      }
    });
    input.addEventListener("blur", () => this.stopAdding());
    this.picker.replaceChildren(input, results);
    this.picker.hidden = false;
    input.focus();
  }

  stopAdding(): void {
    if (!this.adding) return;
    this.adding = false;
    this.picker.hidden = true;
    this.picker.replaceChildren();
    this.render();
  }

  private add(zone: string): void {
    this.stopAdding();
    if (!this.zones.includes(zone)) this.save([...this.zones, zone]);
  }

  private save(zones: string[]): void {
    this.hooks.save(zones);
  }
}
