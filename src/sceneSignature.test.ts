import { describe, expect, it } from "vitest";

import { resolveScenery, sceneSignature } from "./sceneSignature";
import { panelSignature } from "./panelSignature";
import type { Agent, Building, SetupStatus, VillageState } from "./types";

function building(overrides: Partial<Building> = {}): Building {
  return {
    repositoryId: 1,
    owner: "demo",
    name: "alpha",
    fullName: "demo/alpha",
    language: "Rust",
    level: 3,
    rewardedCommits: 30,
    totalCommits: 40,
    lastActivityAt: null,
    htmlUrl: null,
    private: false,
    nextLevelAt: 100,
    toNextLevel: 60,
    kind: "home",
    kindManual: false,
    ...overrides,
  };
}

function agent(overrides: Partial<Agent> = {}): Agent {
  return {
    id: 1,
    name: "Aki",
    status: "idle",
    repositoryId: 1,
    activity: 0,
    lastEventAt: 0,
    lastSeenAt: 0,
    job: "artisan",
    xp: 0,
    level: 2,
    retiredAt: 0,
    career: [],
    ...overrides,
  };
}

function state(overrides: Partial<VillageState> = {}): VillageState {
  return {
    account: null,
    demo: true,
    specialization: "none",
    hasToken: false,
    villages: [],
    activeVillage: 0,
    land: { plots: 0, max: 4, nextCost: 600 },
    seasonal: {
      season: "spring",
      label: "春",
      todayItemId: "sakura",
      collectedToday: false,
      items: [],
    },
    villageRepositories: [],
    buildings: [building()],
    wallet: { gold: 1000, perHour: 3, lastTickAt: 0, incomeBonusPercent: 0 },
    stats: {
      days: [],
      today: 0,
      week: 0,
      month: 0,
      total: 0,
      prMerges: 0,
      issuesClosed: 0,
      releases: 0,
      activeRepos: 1,
    },
    totals: { commitsSeen: 100, commitsRewarded: 30, buildings: 1, events: 0 },
    sync: {
      running: false,
      lastSuccessAt: null,
      lastError: null,
      rateRemaining: null,
      rateResetAt: null,
      selectedRepositories: 1,
      availableRepositories: 1,
    },
    settings: {
      syncIntervalMinutes: 15,
      includeBranches: false,
      maxReposPerRun: 0,
      clickThrough: false,
      alwaysOnTop: true,
      animations: true,
      lowPower: false,
      maskPrivate: true,
      demoMode: true,
      onboardingDone: true,
      sound: true,
      tokenEffects: true,
      chatter: true,
      randomEvents: true,
      windowHeight: 220,
      windowWidth: 1200,
      appreciation: false,
      startHidden: false,
      balancePreset: "standard",
      timeOfDay: "day",
      season: "spring",
      weather: "clear",
      notifyDailyBonus: true,
      notifyLevelUp: true,
      notifyQuestReady: true,
      notificationPreset: "aggregate",
      backupEnabled: true,
      backupDir: "",
      backupLastDate: "",
    },
    decorations: [],
    catalog: [],
    achievements: [],
    rare: [],
    agents: [agent()],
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

const setup: SetupStatus = {
  demo: true,
  onboardingDone: true,
  active: null,
  accounts: [],
  hasToken: false,
};

function scene(next: VillageState, now = new Date(2026, 6, 15, 13, 0, 0)): string {
  return sceneSignature(next, resolveScenery(next.settings, now));
}

describe("sceneSignature", () => {
  it("ignores wallet, timestamps and animation-only settings", () => {
    const base = state();
    const next = state({
      generatedAt: 999,
      wallet: { gold: 5000, perHour: 12, lastTickAt: 77, incomeBonusPercent: 10 },
      settings: {
        ...base.settings,
        animations: false,
        lowPower: true,
        chatter: false,
        tokenEffects: false,
        clickThrough: true,
      },
      agents: [agent({ status: "working", activity: 8, lastEventAt: 55 })],
    });
    expect(scene(next)).toBe(scene(base));
  });

  it("changes when the village visuals change", () => {
    const base = state();
    expect(scene(state({ buildings: [building({ level: 4 })] }))).not.toBe(scene(base));
    expect(
      scene(state({ buildings: [building({ position: 0.5 })] })),
    ).not.toBe(scene(base));
    expect(scene(state({ agents: [agent({ job: "scholar" })] }))).not.toBe(scene(base));
    expect(scene(state({ agents: [agent({ level: 3 })] }))).not.toBe(scene(base));
    expect(scene(state({ land: { plots: 1, max: 4, nextCost: 900 } }))).not.toBe(scene(base));
    expect(scene(state({ specialization: "academy" }))).not.toBe(scene(base));
    expect(scene(state({ totals: { ...base.totals, commitsSeen: 5000 } }))).not.toBe(scene(base));
    expect(
      scene(
        state({
          rare: [
            {
              id: "r1",
              name: "Rare",
              rarity: "legendary",
              hint: "",
              unlockedAt: 1,
              source: "test",
            },
          ],
        }),
      ),
    ).not.toBe(scene(base));
  });

  it("changes with scenery overrides and the clock", () => {
    const base = state({
      settings: { ...state().settings, timeOfDay: "auto", season: "auto", weather: "auto" },
    });
    const noon = new Date(2026, 6, 15, 13, 0, 0);
    const night = new Date(2026, 6, 15, 2, 0, 0);
    expect(scene(base, night)).not.toBe(scene(base, noon));
    expect(
      scene(
        state({
          settings: { ...base.settings, season: "winter", weather: "snow" },
        }),
        noon,
      ),
    ).not.toBe(scene(base, noon));
  });
});

describe("panelSignature", () => {
  it("ignores fields the stats panel does not render", () => {
    const base = state();
    const next = state({ generatedAt: 123, recentEvents: [], agentStats: [] });
    expect(panelSignature("stats", next, null, setup)).toBe(
      panelSignature("stats", base, null, setup),
    );
  });

  it("changes the settings panel when setup or owned state changes", () => {
    const base = state();
    const setupChanged: SetupStatus = { ...setup, onboardingDone: false };
    expect(panelSignature("settings", base, null, setupChanged)).not.toBe(
      panelSignature("settings", base, null, setup),
    );
    expect(
      panelSignature("settings", state({ decorations: ["lantern"] }), null, setup),
    ).not.toBe(panelSignature("settings", base, null, setup));
  });

  it("keeps the building panel scoped to that building and totals", () => {
    const base = state({ buildings: [building(), building({ repositoryId: 2, name: "beta" })] });
    const next = state({
      generatedAt: 10,
      buildings: [
        building({ lastActivityAt: 5 }),
        building({ repositoryId: 2, name: "beta", level: 9 }),
      ],
    });
    const baseBuilding = base.buildings[0];
    expect(panelSignature("building", base, baseBuilding)).toBe(
      panelSignature("building", state({ generatedAt: 5, buildings: [building(), base.buildings[1]] }), building()),
    );
    expect(panelSignature("building", next, next.buildings[0])).not.toBe(
      panelSignature("building", base, baseBuilding),
    );
  });
});
