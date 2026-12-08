import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { icons } from "./icons";
import { describeWeather, formatTemperature, weatherSummary } from "./weather";

describe("weather", () => {
  it("names WMO codes and picks day or night icons for clear skies", () => {
    expect(describeWeather(0, true)).toEqual({ label: "Clear", icon: icons.sun });
    expect(describeWeather(0, false)).toEqual({ label: "Clear", icon: icons.moon });
    expect(describeWeather(2, false).icon).toBe(icons.weather.cloud);
    expect(describeWeather(63, true).label).toBe("Rain");
    expect(describeWeather(75, true)).toEqual({ label: "Heavy snow", icon: icons.weather.snow });
    expect(describeWeather(99, true).icon).toBe(icons.weather.storm);
    expect(describeWeather(42, true).label).toBe("");
  });

  it("rounds temperatures with a real minus sign and no negative zero", () => {
    expect(formatTemperature(6.6)).toBe("7°");
    expect(formatTemperature(-3.4)).toBe("−3°");
    expect(formatTemperature(-0.4)).toBe("0°");
  });

  it("summarises conditions with today's range", () => {
    const w = { kind: "current", place: "Warsaw", temperature: 3, high: 9.2, low: -1.6, code: 3, is_day: true, unit: "celsius" } as const;
    expect(weatherSummary(w)).toBe("Cloudy · H 9° L −2°");
    expect(weatherSummary({ ...w, high: null })).toBe("Cloudy");
  });
});
