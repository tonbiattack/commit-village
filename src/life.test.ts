import { describe, expect, it } from "vitest";

import { ambientRules, petLine, petPause } from "./life";

describe("ambient life", () => {
  it("clears the sky in rain and snow", () => {
    expect(ambientRules("day", "spring", "rain")).toEqual([]);
    expect(ambientRules("night", "summer", "snow")).toEqual([]);
  });

  it("brings butterflies, birds and petals to a clear spring day", () => {
    const kinds = ambientRules("day", "spring", "clear").map((rule) => rule.kind);
    expect(kinds).toContain("butterfly");
    expect(kinds).toContain("bird");
    expect(kinds).toContain("petal");
    expect(kinds).not.toContain("firefly");
    expect(kinds).not.toContain("leaf");
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("lights fireflies and a shooting star on a clear summer night", () => {
    const kinds = ambientRules("night", "summer", "clear").map((rule) => rule.kind);
    expect(kinds).toContain("firefly");
    expect(kinds).toContain("shootingStar");
    expect(kinds).not.toContain("butterfly");
    expect(kinds).not.toContain("bird");
    expect(kinds).not.toContain("petal");
  });

  it("keeps winter quiet", () => {
    expect(ambientRules("day", "winter", "clear").map((rule) => rule.kind)).toEqual(["bird"]);
    expect(ambientRules("night", "winter", "clear").map((rule) => rule.kind)).toEqual(["shootingStar"]);
  });

  it("keeps every rule within sensible bounds", () => {
    for (const phase of ["night", "dawn", "day", "dusk"] as const) {
      for (const season of ["spring", "summer", "autumn", "winter"] as const) {
        for (const rule of ambientRules(phase, season, "clear")) {
          expect(rule.max).toBeGreaterThan(0);
          expect(rule.every).toBeGreaterThan(0);
          expect(rule.maxLife).toBeGreaterThanOrEqual(rule.minLife);
        }
      }
    }
  });

  it("gives the cat a short line and rests longer at night", () => {
    expect(petLine(() => 0).length).toBeGreaterThan(0);
    expect(petLine(() => 0.999).length).toBeGreaterThan(0);
    expect(petPause(true, true, () => 0)).toBeGreaterThan(petPause(false, false, () => 0));
    expect(petPause(true, false, () => 1)).toBeGreaterThan(petPause(false, false, () => 1));
  });
});
