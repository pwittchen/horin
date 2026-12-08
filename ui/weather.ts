// Weather in the sidebar, above the time zones (SPEC.md §5.2), shown only with
// `[ui] show_weather` on: the place, its conditions, today's high and low and the temperature
// now, for the Mac's current location (see core/src/weather.rs). Refreshed every 30 minutes.

import { api, message, type WeatherReport } from "./api";
import { showMenu } from "./context";
import { icons } from "./icons";
import { el, state } from "./state";
import { formatTime } from "./time";

export interface WeatherHooks {
  /** Turns the weather off (the row's context menu). */
  hide: () => void;
}

const MINUTE = 60_000;
/** How often the conditions are fetched again. */
const REFRESH = 30 * MINUTE;
/** How soon to try again after a failure. */
const RETRY = 5 * MINUTE;

type Current = Extract<WeatherReport, { kind: "current" }>;

/** A WMO weather interpretation code as words and an icon. */
export function describeWeather(code: number, isDay: boolean): { label: string; icon: string } {
  const clear = isDay ? icons.sun : icons.moon;
  const w = icons.weather;
  if (code === 0) return { label: "Clear", icon: clear };
  if (code === 1) return { label: "Mostly clear", icon: clear };
  if (code === 2) return { label: "Partly cloudy", icon: isDay ? w.partly : w.cloud };
  if (code === 3) return { label: "Cloudy", icon: w.cloud };
  if (code === 45 || code === 48) return { label: "Fog", icon: w.fog };
  if (code >= 51 && code <= 55) return { label: "Drizzle", icon: w.drizzle };
  if (code === 56 || code === 57) return { label: "Freezing drizzle", icon: w.drizzle };
  if (code === 61) return { label: "Light rain", icon: w.rain };
  if (code === 63) return { label: "Rain", icon: w.rain };
  if (code === 65) return { label: "Heavy rain", icon: w.rain };
  if (code === 66 || code === 67) return { label: "Freezing rain", icon: w.rain };
  if (code === 71) return { label: "Light snow", icon: w.snow };
  if (code === 73) return { label: "Snow", icon: w.snow };
  if (code === 75) return { label: "Heavy snow", icon: w.snow };
  if (code === 77) return { label: "Snow grains", icon: w.snow };
  if (code >= 80 && code <= 82) return { label: "Rain showers", icon: w.rain };
  if (code === 85 || code === 86) return { label: "Snow showers", icon: w.snow };
  if (code === 95) return { label: "Thunderstorm", icon: w.storm };
  if (code === 96 || code === 99) return { label: "Thunderstorm, hail", icon: w.storm };
  return { label: "", icon: w.cloud };
}

/** A whole-degree temperature: "7°", "−3°" (a real minus sign; never "−0°"). */
export function formatTemperature(t: number): string {
  const r = Math.round(t);
  return `${r < 0 ? "−" : ""}${Math.abs(r)}°`;
}

/** "Cloudy · H 9° L 3°". */
export function weatherSummary(w: Current): string {
  const { label } = describeWeather(w.code, w.is_day);
  const range = w.high != null && w.low != null ? `H ${formatTemperature(w.high)} L ${formatTemperature(w.low)}` : "";
  return [label, range].filter(Boolean).join(" · ");
}

export class Weather {
  private readonly body = el("div", "weather-body");
  private report: WeatherReport | null = null;
  /** The last conditions fetched, kept on screen when a later refresh fails. */
  private last: { current: Current; at: number } | null = null;
  private fetchedAt = 0;
  /** The unit setting the shown report was fetched with. */
  private fetchedUnit = "";
  private loading = false;

  constructor(
    private readonly root: HTMLElement,
    private readonly hooks: WeatherHooks,
  ) {
    const head = el("div", "clock-head");
    head.append(el("span", "", "Weather"));
    root.append(head, this.body);
    root.hidden = true;
  }

  private get enabled(): boolean {
    return !!state.cfg.ui?.show_weather;
  }

  private get unit(): string {
    return state.cfg.ui?.weather_unit ?? "system";
  }

  /** Called when the config changes and every minute: shows or hides the weather and fetches
   *  it when it's due. */
  update(): void {
    this.root.hidden = !this.enabled;
    if (!this.enabled) return;
    const now = Date.now();
    const due = this.report?.kind === "current" ? REFRESH : RETRY;
    if (!this.report || this.fetchedUnit !== this.unit || now - this.fetchedAt >= due) void this.refresh();
    this.render();
  }

  /** Fetches the weather now. */
  async refresh(): Promise<void> {
    if (this.loading || !this.enabled) return;
    this.loading = true;
    const unit = this.unit;
    if (!this.report) this.render();
    try {
      this.report = await api.weather(unit);
    } catch (e) {
      this.report = { kind: "failed", error: message(e) };
    }
    this.loading = false;
    this.fetchedAt = Date.now();
    this.fetchedUnit = unit;
    if (this.report.kind === "current") this.last = { current: this.report, at: this.fetchedAt };
    this.render();
    // The unit changed while fetching: fetch again in the new one.
    if (this.enabled && this.unit !== unit) void this.refresh();
  }

  private render(): void {
    if (!this.enabled) return;
    const r = this.report;
    // A failed refresh keeps the last conditions for up to two hours.
    const shown = r?.kind === "current" ? this.last : r?.kind === "failed" && this.last && Date.now() - this.last.at < 4 * REFRESH ? this.last : null;
    if (shown) {
      this.body.replaceChildren(this.currentRow(shown.current, shown.at));
    } else if (!r || this.loading) {
      this.body.replaceChildren(this.note("Finding your location…"));
    } else if (r.kind === "no-location" && r.denied) {
      const open = el("button", "text-link", "Open Settings");
      open.type = "button";
      open.addEventListener("click", () => void api.openSystemSettings("location").catch(() => {}));
      this.body.replaceChildren(this.note("Location access is off for horin.", open));
    } else if (r.kind === "no-location") {
      this.body.replaceChildren(this.note("Location unavailable"));
    } else {
      const n = this.note("Weather unavailable");
      if (r.kind === "failed") n.title = r.error;
      this.body.replaceChildren(n);
    }
  }

  private currentRow(w: Current, at: number): HTMLElement {
    const row = el("div", "clock-row weather-row");
    row.title = `Updated ${formatTime(at)} · Weather data by Open-Meteo.com`;
    const { label, icon } = describeWeather(w.code, w.is_day);
    const glyph = el("span", "weather-icon");
    glyph.innerHTML = icon;
    glyph.setAttribute("aria-label", label);
    const name = el("div", "clock-name");
    name.append(el("span", "clock-city", w.place || "Current location"), el("span", "clock-offset", weatherSummary(w)));
    row.append(glyph, name, el("span", "weather-temp tabular", formatTemperature(w.temperature)));
    row.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      showMenu([
        { label: "Refresh Weather", action: () => void this.refresh() },
        { label: "Hide Weather", action: () => this.hooks.hide() },
      ]);
    });
    return row;
  }

  private note(text: string, action?: HTMLElement): HTMLElement {
    const n = el("div", "clock-none weather-note", text);
    if (action) n.append(" ", action);
    return n;
  }
}
