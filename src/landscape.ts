import type { VillageState } from "./types";

/**
 * Pure rules that turn long-term village progress into visible landscape.
 *
 * The numbers here are deliberately coarse: they decide *what kind of place*
 * the village has become (a hamlet, a town, a city), never a currency or a
 * goal the user has to collect. Idle time never lowers the stage.
 */
export type SettlementStage = "hamlet" | "town" | "city";

export interface LandscapeInput {
  commitsSeen: number;
  buildingCount: number;
  shopCount: number;
}

export interface LandscapePlan {
  stage: SettlementStage;
  /** Non-negative progress score used only for choosing the stage. */
  points: number;
  roadKind: "path" | "cobble" | "avenue";
  roadWidth: number;
  /** Width of the public square added after the plots (0 = none yet). */
  plazaWidth: number;
  plazaKind: "none" | "fountain" | "monument";
  /** Scale of the distant town silhouette (0.55 .. 1.1). */
  skylineScale: number;
  /** 0..1 chance that a backdrop house is drawn (sparser early on). */
  skylineDensity: number;
  /** Height of the second backdrop row, 0 when it is absent. */
  midRowScale: number;
  clockTower: boolean;
  citySpire: boolean;
  /** Distance between street lamps; 0 means no lamps. */
  lampSpacing: number;
  marketStalls: number;
  /** Extra glowing windows / bunting for a mature city. */
  festivalLanterns: boolean;
}

export const HAMLET_MAX_POINTS = 200;
export const TOWN_MAX_POINTS = 1200;

/** Buildings count a little, but the age comes from tracked commits. */
export function landscapePoints(input: LandscapeInput): number {
  return Math.max(0, Math.floor(input.commitsSeen)) +
    Math.max(0, Math.floor(input.buildingCount)) * 6;
}

export function settlementStage(points: number): SettlementStage {
  if (points >= TOWN_MAX_POINTS) return "city";
  if (points >= HAMLET_MAX_POINTS) return "town";
  return "hamlet";
}

export function landscapePlan(input: LandscapeInput): LandscapePlan {
  const points = landscapePoints(input);
  const stage = settlementStage(points);
  const shops = Math.max(0, Math.floor(input.shopCount));
  if (stage === "city") {
    return {
      stage,
      points,
      roadKind: "avenue",
      roadWidth: 22,
      plazaWidth: 92,
      plazaKind: "monument",
      skylineScale: 1.08,
      skylineDensity: 1,
      midRowScale: 1.08,
      clockTower: true,
      citySpire: true,
      lampSpacing: 120,
      marketStalls: Math.min(2, shops),
      festivalLanterns: true,
    };
  }
  if (stage === "town") {
    return {
      stage,
      points,
      roadKind: "cobble",
      roadWidth: 16,
      plazaWidth: 56,
      plazaKind: "fountain",
      skylineScale: 0.86,
      skylineDensity: 0.82,
      midRowScale: 0.92,
      clockTower: true,
      citySpire: false,
      lampSpacing: 168,
      marketStalls: Math.min(1, shops),
      festivalLanterns: false,
    };
  }
  return {
    stage,
    points,
    roadKind: "path",
    roadWidth: 10,
    plazaWidth: 0,
    plazaKind: "none",
    skylineScale: 0.56,
    skylineDensity: 0.48,
    midRowScale: 0,
    clockTower: false,
    citySpire: false,
    lampSpacing: 0,
    marketStalls: 0,
    festivalLanterns: false,
  };
}

export function landscapeForState(
  state: Pick<VillageState, "totals" | "buildings">,
): LandscapePlan {
  return landscapePlan({
    commitsSeen: state.totals.commitsSeen,
    buildingCount: state.buildings.length,
    shopCount: state.buildings.filter((building) => building.kind === "shop").length,
  });
}
