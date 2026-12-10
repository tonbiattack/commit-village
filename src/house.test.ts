import { describe, expect, it } from 'vitest';

import { HOUSE_TIER_LABELS, houseMilestones, houseTier, houseWindowCount } from './house';

describe('houseTier', () => {
  it('grows through four silhouettes', () => {
    expect(houseTier(0)).toBe(1);
    expect(houseTier(2)).toBe(1);
    expect(houseTier(3)).toBe(2);
    expect(houseTier(5)).toBe(2);
    expect(houseTier(6)).toBe(3);
    expect(houseTier(8)).toBe(3);
    expect(houseTier(9)).toBe(4);
    expect(houseTier(30)).toBe(4);
  });

  it('has a label for every tier', () => {
    for (const tier of [1, 2, 3, 4] as const) {
      expect(HOUSE_TIER_LABELS[tier].length).toBeGreaterThan(0);
    }
  });
});

describe('houseWindowCount', () => {
  it('adds windows as the house grows', () => {
    expect(houseWindowCount(1)).toBe(1);
    expect(houseWindowCount(3)).toBe(2);
    expect(houseWindowCount(6)).toBe(3);
    expect(houseWindowCount(10)).toBe(3);
  });
});

describe('houseMilestones', () => {
  it('unlocks ornaments at milestones', () => {
    expect(houseMilestones(4)).toEqual({ flag: false, banner: false, beacon: false });
    expect(houseMilestones(5).flag).toBe(true);
    expect(houseMilestones(8).banner).toBe(true);
    expect(houseMilestones(10)).toEqual({ flag: true, banner: true, beacon: true });
  });
});
