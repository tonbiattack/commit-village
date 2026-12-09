import type { Snapshot, VillageState } from "./types";

/**
 * Projects a historical snapshot onto the current village: the same
 * repositories and kinds, but with the levels and totals of that day.
 */
export function frameState(base: VillageState, frame: Snapshot): VillageState {
  const levels = new Map(frame.levels.map((entry) => [entry.repositoryId, entry.level]));
  const buildings = base.buildings
    .map((building) => ({ ...building, level: levels.get(building.repositoryId) ?? 0 }))
    .filter((building) => building.level > 0);

  return {
    ...base,
    buildings,
    wallet: { ...base.wallet, gold: frame.gold },
    stats: { ...base.stats, total: frame.commitsRewarded },
    totals: {
      ...base.totals,
      commitsSeen: frame.commitsSeen,
      commitsRewarded: frame.commitsRewarded,
      buildings: buildings.length,
    },
  };
}

/** SVG polyline points for a value series, scaled into a width x height box. */
export function sparkline(values: number[], width: number, height: number): string {
  if (values.length === 0) return "";
  const max = Math.max(...values);
  const min = Math.min(...values);
  const span = Math.max(max - min, 1);
  return values
    .map((value, index) => {
      const x = values.length === 1 ? width / 2 : (index / (values.length - 1)) * width;
      const y = height - ((value - min) / span) * height;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}
