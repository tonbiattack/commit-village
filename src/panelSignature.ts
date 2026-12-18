import type { Building, SetupStatus, VillageState } from "./types";

export type PanelKind = "settings" | "stats" | "building";

const SETTINGS_FIELDS = [
  "account",
  "agentStats",
  "agentTools",
  "agents",
  "auth",
  "backfill",
  "backfillDays",
  "buildings",
  "catalog",
  "decorations",
  "demo",
  "facilities",
  "hasToken",
  "land",
  "localRepos",
  "newRepositories",
  "prestige",
  "relations",
  "seasonal",
  "settings",
  "specialization",
  "sync",
  "totals",
  "trade",
  "villageRepositories",
  "villages",
  "wallet",
] as const;

const STATS_FIELDS = [
  "achievements",
  "quests",
  "rare",
  "stats",
  "sync",
  "totals",
  "wallet",
] as const;

/**
 * Fingerprint of the parts of the state a panel renders. Polls that only
 * advance timestamps (generatedAt, lastTickAt, countdowns) produce the same
 * signature, so an open panel does not rebuild its DOM every few seconds.
 * Editing fields are suppressed separately via `isEditing`.
 */
export function panelSignature(
  kind: PanelKind,
  state: VillageState,
  building?: Building | null,
  setup?: SetupStatus | null,
): string {
  if (kind === "stats") {
    return JSON.stringify(STATS_FIELDS.map((field) => [field, state[field]]));
  }
  if (kind === "building") {
    return JSON.stringify({
      // The whole building record: the panel shows PRs, durations and level
      // span, all of which can change without repositoryId/name changing.
      building: building ?? null,
      totals: state.totals,
      wallet: state.wallet,
    });
  }
  return JSON.stringify([
    ...SETTINGS_FIELDS.map((field) => [field, state[field]]),
    // The onboarding card and the account switcher read the setup status.
    setup
      ? {
          demo: setup.demo,
          onboardingDone: setup.onboardingDone,
          hasToken: setup.hasToken,
          active: setup.active,
          accounts: setup.accounts,
        }
      : null,
  ]);
}
