/**
 * Pure helpers for the house silhouette.
 *
 * The renderer decides what to draw, these functions decide how much: one
 * source of truth for the level thresholds keeps the sprite, the labels and
 * the tests in agreement.
 */

export type HouseTier = 1 | 2 | 3 | 4;

export const HOUSE_TIER_LABELS: Record<HouseTier, string> = {
  1: '小屋',
  2: '二階家',
  3: '塔屋',
  4: '城',
};

/** 1-2: cottage, 3-5: two floors, 6-8: tower, 9+: landmark. */
export function houseTier(level: number): HouseTier {
  if (level >= 9) return 4;
  if (level >= 6) return 3;
  if (level >= 3) return 2;
  return 1;
}

/** Windows per floor. More floors and wider houses get more light. */
export function houseWindowCount(level: number): number {
  const tier = houseTier(level);
  if (tier >= 3) return 3;
  if (tier === 2) return 2;
  return 1;
}

export interface HouseMilestones {
  /** Small pennant on the roof, from level 5. */
  flag: boolean;
  /** Hanging banner, from level 8. */
  banner: boolean;
  /** Lit beacon at the very top, from level 10. */
  beacon: boolean;
}

export function houseMilestones(level: number): HouseMilestones {
  return {
    flag: level >= 5,
    banner: level >= 8,
    beacon: level >= 10,
  };
}
