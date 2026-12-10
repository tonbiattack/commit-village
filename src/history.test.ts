import { describe, expect, it } from "vitest";

import { frameState, sparkline } from "./history";
import type { Snapshot, VillageState } from "./types";

function village(overrides: Partial<VillageState> = {}): VillageState {
  return {
    account: null,
    demo: true,
    specialization: "none",
    hasToken: false,
    villages: [],
    activeVillage: 0,
    land: { plots: 0, max: 4, nextCost: 600 },
    seasonal: { season: 'spring', label: '春', todayItemId: 'sakura', collectedToday: false, items: [] },
    villageRepositories: [],
    buildings: [
      {
        repositoryId: 1,
        owner: "demo",
        name: "alpha",
        fullName: "demo/alpha",
        language: "Rust",
        level: 5,
        rewardedCommits: 500,
        totalCommits: 600,
        lastActivityAt: null,
        htmlUrl: null,
        private: false,
        nextLevelAt: 1000,
        toNextLevel: 400,
        kind: "arcade",
        kindManual: false,
      },
      {
        repositoryId: 2,
        owner: "demo",
        name: "beta",
        fullName: "demo/beta",
        language: "TypeScript",
        level: 2,
        rewardedCommits: 40,
        totalCommits: 50,
        lastActivityAt: null,
        htmlUrl: null,
        private: false,
        nextLevelAt: 100,
        toNextLevel: 60,
        kind: "home",
        kindManual: false,
      },
    ],
    wallet: { gold: 9999, perHour: 3, lastTickAt: 0, incomeBonusPercent: 0 },
    stats: {
      days: [],
      today: 3,
      week: 9,
      month: 20,
      total: 640,
      prMerges: 0,
      issuesClosed: 0,
      releases: 0,
      activeRepos: 2,
    },
    totals: { commitsSeen: 650, commitsRewarded: 540, buildings: 2, events: 0 },
    sync: { running: false, lastSuccessAt: null, lastError: null, rateRemaining: null, rateResetAt: null, selectedRepositories: 0, availableRepositories: 0 },
    settings: {} as VillageState["settings"],
    decorations: [],
    catalog: [],
    achievements: [],
  rare: [],
    agents: [],
    relations: [],
    trade: { offers: [], visitors: [], visitGold: 30, visitsRemaining: 2 },
  agentStats: [],
    quests: [],
    facilities: [],
    prestige: {
      count: 0,
      renown: 0,
      multiplier: 1,
      gain: 10,
      canPrestige: false,
      totalCommits: 0,
      requiredCommits: 5000,
    },
    auth: null,
    recentEvents: [],
    randomEvents: [],
    newRepositories: [],
    backfill: null,
    backfillDays: 90,
    localRepos: [],
    agentTools: [],
    generatedAt: 0,
    ...overrides,
  };
}

const frame: Snapshot = {
  day: "2026-11-01",
  capturedAt: 1,
  commitsSeen: 300,
  commitsRewarded: 260,
  gold: 1800,
  buildings: 1,
  levels: [
    { repositoryId: 1, level: 3 },
    { repositoryId: 2, level: 0 },
  ],
};

describe("frameState", () => {
  it("applies the levels and totals of the snapshot", () => {
    const view = frameState(village(), frame);
    expect(view.buildings).toHaveLength(1);
    expect(view.buildings[0].repositoryId).toBe(1);
    expect(view.buildings[0].level).toBe(3);
    expect(view.wallet.gold).toBe(1800);
    expect(view.totals.commitsRewarded).toBe(260);
    expect(view.totals.buildings).toBe(1);
  });

  it("keeps the repository identity of the current village", () => {
    const view = frameState(village(), frame);
    expect(view.buildings[0].name).toBe("alpha");
    expect(view.buildings[0].kind).toBe("arcade");
  });
});

describe("sparkline", () => {
  it("returns one point per value", () => {
    const points = sparkline([1, 4, 2, 8], 100, 40).split(" ");
    expect(points).toHaveLength(4);
    expect(points[0]).toBe("0.0,40.0");
    expect(points[3]).toBe("100.0,0.0");
  });

  it("centres a single value and handles empty input", () => {
    expect(sparkline([5], 100, 40)).toBe("50.0,40.0");
    expect(sparkline([], 100, 40)).toBe("");
  });
});
