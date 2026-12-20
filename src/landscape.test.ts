import { describe, expect, it } from "vitest";
import {
  HAMLET_MAX_POINTS,
  TOWN_MAX_POINTS,
  landscapePlan,
  landscapePoints,
  settlementStage,
} from "./landscape";

describe("landscape growth", () => {
  it("promotes a hamlet to a town and a city at stable thresholds", () => {
    expect(settlementStage(HAMLET_MAX_POINTS - 1)).toBe("hamlet");
    expect(settlementStage(HAMLET_MAX_POINTS)).toBe("town");
    expect(settlementStage(TOWN_MAX_POINTS - 1)).toBe("town");
    expect(settlementStage(TOWN_MAX_POINTS)).toBe("city");
  });

  it("gives each stage visibly different streets and skyline", () => {
    const hamlet = landscapePlan({ commitsSeen: 0, buildingCount: 0, shopCount: 0 });
    const town = landscapePlan({ commitsSeen: 400, buildingCount: 5, shopCount: 2 });
    const city = landscapePlan({ commitsSeen: 2400, buildingCount: 18, shopCount: 6 });

    expect(hamlet.stage).toBe("hamlet");
    expect(town.stage).toBe("town");
    expect(city.stage).toBe("city");

    expect(hamlet.plazaWidth).toBe(0);
    expect(hamlet.clockTower).toBe(false);
    expect(hamlet.lampSpacing).toBe(0);
    expect(town.plazaWidth).toBeGreaterThan(0);
    expect(town.plazaKind).toBe("fountain");
    expect(city.plazaWidth).toBeGreaterThan(town.plazaWidth);
    expect(city.plazaKind).toBe("monument");
    expect(city.roadWidth).toBeGreaterThan(town.roadWidth);
    expect(city.skylineScale).toBeGreaterThan(town.skylineScale);
    expect(city.skylineDensity).toBeGreaterThan(town.skylineDensity);
    expect(city.lampSpacing).toBeGreaterThan(0);
    expect(city.lampSpacing).toBeLessThan(town.lampSpacing);
    expect(city.marketStalls).toBeGreaterThanOrEqual(town.marketStalls);
  });

  it("counts shops for market stalls without requiring game rewards", () => {
    expect(landscapePlan({ commitsSeen: 400, buildingCount: 5, shopCount: 0 }).marketStalls).toBe(0);
    expect(landscapePlan({ commitsSeen: 400, buildingCount: 5, shopCount: 3 }).marketStalls).toBe(1);
    expect(landscapePlan({ commitsSeen: 2400, buildingCount: 18, shopCount: 3 }).marketStalls).toBe(2);
  });

  it("never goes backwards when the village is idle or data is negative", () => {
    const before = landscapePlan({ commitsSeen: 900, buildingCount: 10, shopCount: 2 });
    const after = landscapePlan({ commitsSeen: 900, buildingCount: 10, shopCount: 2 });
    expect(after).toEqual(before);
    expect(landscapePoints({ commitsSeen: -50, buildingCount: -1, shopCount: 0 })).toBe(0);
    expect(landscapePlan({ commitsSeen: 0, buildingCount: 0, shopCount: 0 }).stage).toBe("hamlet");
  });
});
