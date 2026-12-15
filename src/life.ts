/**
 * Small ambient life around the village: butterflies, fireflies, birds,
 * falling petals and leaves, and the occasional shooting star.
 *
 * Kept as pure scheduling rules so the renderer stays a thin animation layer
 * and the timing can be unit tested. Everything here is cosmetic: no state is
 * persisted and nothing depends on GitHub activity.
 */
import type { DayPhase } from './format';
import type { SceneryWeather } from './scenery';
import type { Season } from './season';

export type AmbientKind =
  | 'butterfly'
  | 'firefly'
  | 'bird'
  | 'petal'
  | 'leaf'
  | 'shootingStar';

export interface AmbientRule {
  kind: AmbientKind;
  /** How many of this kind may be alive at once. */
  max: number;
  /** Seconds between spawns at normal speed. */
  every: number;
  minLife: number;
  maxLife: number;
}

/**
 * Which critters fit the current scenery. Rain and snow already have their own
 * particles, so they only add the shooting star on a clear night.
 */
export function ambientRules(
  phase: DayPhase,
  season: Season,
  weather: SceneryWeather,
): AmbientRule[] {
  if (weather !== 'clear') return [];
  const rules: AmbientRule[] = [];
  const warmSeason = season !== 'winter';
  const night = phase === 'night';
  const bright = phase === 'day' || phase === 'dawn';

  if (!night) {
    rules.push({ kind: 'bird', max: 1, every: 17, minLife: 9, maxLife: 14 });
  }
  if (warmSeason && bright) {
    rules.push({ kind: 'butterfly', max: 2, every: 6, minLife: 8, maxLife: 13 });
  }
  if (warmSeason && (night || phase === 'dusk')) {
    rules.push({
      kind: 'firefly',
      max: night ? 6 : 3,
      every: night ? 1.8 : 3,
      minLife: 6,
      maxLife: 10,
    });
  }
  if (season === 'spring' && !night) {
    rules.push({ kind: 'petal', max: 5, every: 4.2, minLife: 5, maxLife: 8 });
  }
  if (season === 'autumn' && !night) {
    rules.push({ kind: 'leaf', max: 5, every: 4.2, minLife: 5, maxLife: 8 });
  }
  if (night) {
    rules.push({ kind: 'shootingStar', max: 1, every: 26, minLife: 0.9, maxLife: 1.3 });
  }
  return rules;
}

export type Random = () => number;

/** How long the cat waits before wandering again. */
export function petPause(night: boolean, lowPower: boolean, rng: Random = Math.random): number {
  const base = night ? 6 : 3;
  const spread = night ? 6 : 4;
  const pause = base + rng() * spread;
  return lowPower ? pause * 2 : pause;
}

const PET_LINES = ['にゃー', 'ごろごろ…', 'にゃっ', 'ふぁ〜…', 'みゃあ', 'ゴロゴロ', 'にゃーん'];

/** A short, friendly line when the village cat is petted. */
export function petLine(rng: Random = Math.random): string {
  return PET_LINES[Math.floor(rng() * PET_LINES.length)] ?? PET_LINES[0];
}
