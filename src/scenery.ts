import { dayPhase, type DayPhase } from "./format";
import { seasonOf, type Season } from "./season";

export type SceneryWeather = "clear" | "rain" | "snow";

const FIXED_PHASES: Record<string, DayPhase> = {
  morning: "dawn",
  day: "day",
  evening: "dusk",
  night: "night",
};

const SEASONS: Season[] = ["spring", "summer", "autumn", "winter"];

/** "auto" follows the local clock; a fixed value wins until changed. */
export function resolvePhase(now: Date, timeOfDay: string): DayPhase {
  return FIXED_PHASES[timeOfDay] ?? dayPhase(now.getHours());
}

export function resolveSeason(now: Date, season: string): Season {
  return SEASONS.includes(season as Season) ? (season as Season) : seasonOf(now.getMonth() + 1);
}

/** "auto" shows snow in winter and nothing otherwise. */
export function resolveWeather(season: Season, weather: string): SceneryWeather {
  if (weather === "clear" || weather === "rain" || weather === "snow") return weather;
  return season === "winter" ? "snow" : "clear";
}
