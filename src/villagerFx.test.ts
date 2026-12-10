import { describe, expect, it } from "vitest";

import {
  MAX_FX_AGENTS,
  ambientInterval,
  completionBurst,
  effectsAllowed,
  sparkInterval,
  villagerMood,
} from "./villagerFx";

describe("villagerMood", () => {
  it("maps the three known states", () => {
    expect(villagerMood("working")).toBe("work");
    expect(villagerMood("idle")).toBe("wait");
    expect(villagerMood("resting")).toBe("rest");
  });

  it("does not guess unknown states", () => {
    expect(villagerMood("sleeping")).toBe("unknown");
    expect(villagerMood("")).toBe("unknown");
  });
});

describe("effectsAllowed", () => {
  it("skips effects in low-power mode, while paused, or with many agents", () => {
    expect(effectsAllowed(2, false, true)).toBe(true);
    expect(effectsAllowed(2, true, true)).toBe(false);
    expect(effectsAllowed(2, false, false)).toBe(false);
    expect(effectsAllowed(MAX_FX_AGENTS + 1, false, true)).toBe(false);
  });
});

describe("sparkInterval", () => {
  it("only sparkles for working agents", () => {
    expect(sparkInterval("wait", 4)).toBeNull();
    expect(sparkInterval("rest", 4)).toBeNull();
    expect(sparkInterval("unknown", 4)).toBeNull();
    expect(sparkInterval("work", 0)).toBeCloseTo(3.2);
  });

  it("gets faster with activity but never below one second", () => {
    expect(sparkInterval("work", 1)).toBeLessThan(sparkInterval("work", 0)!);
    expect(sparkInterval("work", 99)).toBe(1);
    expect(sparkInterval("work", Number.NaN)).toBeCloseTo(3.2);
  });
});

describe("completionBurst", () => {
  it("fires only when a working agent finishes", () => {
    expect(completionBurst("working", "idle")).toBe(true);
    expect(completionBurst("working", "resting")).toBe(true);
    expect(completionBurst("idle", "working")).toBe(false);
    expect(completionBurst(null, "idle")).toBe(false);
  });
});

describe("ambientInterval", () => {
  it("marks only resting villagers", () => {
    expect(ambientInterval("rest")).toBe(4.5);
    expect(ambientInterval("work")).toBeNull();
    expect(ambientInterval("wait")).toBeNull();
  });
});
