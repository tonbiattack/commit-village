import { describe, expect, it } from "vitest";
import { commitsToNext, stageFor, STAGES } from "./stage";

describe("stageFor", () => {
  it("uses the documented boundaries", () => {
    expect(stageFor(0).stage.id).toBe("hamlet");
    expect(stageFor(99).stage.id).toBe("hamlet");
    expect(stageFor(100).stage.id).toBe("village");
    expect(stageFor(999).stage.id).toBe("village");
    expect(stageFor(1000).stage.id).toBe("town");
    expect(stageFor(4999).stage.id).toBe("town");
    expect(stageFor(5000).stage.id).toBe("city");
    expect(stageFor(19_999).stage.id).toBe("city");
    expect(stageFor(20_000).stage.id).toBe("metropolis");
    expect(stageFor(49_999).stage.id).toBe("metropolis");
    expect(stageFor(50_000).stage.id).toBe("megacity");
    expect(stageFor(1_000_000).stage.id).toBe("megacity");
  });

  it("reports progress within the current stage", () => {
    expect(stageFor(100).percent).toBe(0);
    expect(stageFor(550).percent).toBe(50);
    expect(stageFor(999).percent).toBe(100);
    expect(stageFor(5000).percent).toBe(0);
    expect(stageFor(5000).next?.id).toBe("metropolis");
    expect(stageFor(50_000).percent).toBe(100);
    expect(stageFor(50_000).next).toBeNull();
  });

  it("keeps stages ordered and clamps negative input", () => {
    for (let i = 1; i < STAGES.length; i += 1) {
      expect(STAGES[i].minCommits).toBeGreaterThan(STAGES[i - 1].minCommits);
      expect(STAGES[i].skyline).toBeGreaterThan(STAGES[i - 1].skyline);
    }
    expect(stageFor(-5).stage.id).toBe("hamlet");
  });
});

describe("commitsToNext", () => {
  it("counts down to the next stage", () => {
    expect(commitsToNext(0)).toBe(100);
    expect(commitsToNext(550)).toBe(450);
    expect(commitsToNext(5000)).toBe(15_000);
    expect(commitsToNext(50_000)).toBeNull();
  });
});
