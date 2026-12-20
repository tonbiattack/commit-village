import type { VillageState } from "./types";
import { resolvePhase, resolveSeason, resolveWeather, type SceneryWeather } from "./scenery";
import type { DayPhase } from "./format";
import type { Season } from "./season";

export interface ResolvedScenery {
  phase: DayPhase;
  season: Season;
  weather: SceneryWeather;
}

/** Resolves the user overrides once so the signature and renderer agree. */
export function resolveScenery(
  settings: Pick<VillageState["settings"], "timeOfDay" | "season" | "weather">,
  now: Date = new Date(),
): ResolvedScenery {
  const season = resolveSeason(now, settings.season);
  return {
    phase: resolvePhase(now, settings.timeOfDay),
    season,
    weather: resolveWeather(season, settings.weather),
  };
}

/**
 * A compact fingerprint of every state field the village renderer reads.
 * Used to skip rebuilding all Pixi layers when a poll returns the same scene.
 * Settings that only toggle animation or input (animations, lowPower, ...)
 * are handled by the renderer without a rebuild and are left out.
 */
export function sceneSignature(state: VillageState, scenery: ResolvedScenery): string {
  const buildings = state.buildings.map((building) => [
    building.repositoryId,
    building.level,
    building.name,
    building.language,
    building.kind,
    building.position ?? null,
  ]);
  const agents = state.agents.map((agent) => [
    agent.id,
    agent.name,
    agent.job,
    agent.level,
    agent.repositoryId ?? null,
    agent.retiredAt > 0,
  ]);
  const rare = state.rare
    .filter((villager) => villager.unlockedAt !== null)
    .map((villager) => [villager.id, villager.rarity]);
  const events = state.randomEvents.map((event) => [event.id, event.kind]);
  const relations = state.relations.map((relation) => [relation.aId, relation.bId, relation.tier]);
  const decorations = [...state.decorations].sort();
  const catalog = state.catalog
    .filter((item) => decorations.includes(item.id))
    .map((item) => [item.id, item.position ?? null])
    .sort((a, b) => String(a[0]).localeCompare(String(b[0])));
  return JSON.stringify([
    scenery.phase,
    scenery.season,
    scenery.weather,
    buildings,
    agents,
    rare,
    events,
    relations,
    decorations,
    catalog,
    state.land?.plots ?? 0,
    state.seasonal?.collectedToday ?? false,
    state.seasonal?.label ?? null,
    state.seasonal?.items.map((item) => item.id) ?? [],
    state.specialization,
    state.totals.commitsSeen,
    state.settings.appreciation,
  ]);
}
