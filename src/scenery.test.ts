import { describe, expect, it } from "vitest";

import { resolvePhase, resolveSeason, resolveWeather } from "./scenery";

describe("scenery overrides", () => {
  const noon = new Date(2026, 6, 15, 13, 0, 0);

  it("follows the clock when set to auto", () => {
    expect(resolvePhase(noon, "auto")).toBe("day");
    expect(resolvePhase(new Date(2026, 6, 15, 2, 0, 0), "auto")).toBe("night");
  });

  it("uses fixed times of day", () => {
    expect(resolvePhase(noon, "night")).toBe("night");
    expect(resolvePhase(noon, "morning")).toBe("dawn");
    expect(resolvePhase(noon, "evening")).toBe("dusk");
  });

  it("uses fixed seasons and falls back to the calendar", () => {
    expect(resolveSeason(noon, "winter")).toBe("winter");
    expect(resolveSeason(noon, "auto")).toBe("summer");
    expect(resolveSeason(new Date(2026, 0, 10), "auto")).toBe("winter");
  });

  it("shows snow by default only in winter", () => {
    expect(resolveWeather("winter", "auto")).toBe("snow");
    expect(resolveWeather("summer", "auto")).toBe("clear");
    expect(resolveWeather("summer", "rain")).toBe("rain");
    expect(resolveWeather("winter", "clear")).toBe("clear");
  });
});
