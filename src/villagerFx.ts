/** Pure rules for how a villager reacts to an agent's reported state. */
export type VillagerMood = "work" | "wait" | "rest" | "unknown";

/** Above this many named agents the per-agent sparkles are skipped. */
export const MAX_FX_AGENTS = 16;

export function villagerMood(status: string): VillagerMood {
  switch (status) {
    case "working":
      return "work";
    case "idle":
      return "wait";
    case "resting":
      return "rest";
    default:
      // Unknown states are shown as-is; never infer "working" from them.
      return "unknown";
  }
}

export function effectsAllowed(agentCount: number, lowPower: boolean, animations: boolean): boolean {
  return animations && !lowPower && agentCount <= MAX_FX_AGENTS;
}

/**
 * Seconds between small work sparkles. Busier agents (higher activity) sparkle
 * more often, but the interval never drops below one second.
 */
export function sparkInterval(mood: VillagerMood, activity: number): number | null {
  if (mood !== "work") return null;
  const clamped = Math.min(Math.max(Number.isFinite(activity) ? activity : 0, 0), 12);
  return Math.max(1, 3.2 / (1 + clamped * 0.35));
}

/** A finished turn (working -> idle/resting) earns one short burst. */
export function completionBurst(previous: string | null, next: string): boolean {
  return previous === "working" && (next === "idle" || next === "resting");
}

/** Seconds between ambient marks, or null when the mood has none. */
export function ambientInterval(mood: VillagerMood): number | null {
  return mood === "rest" ? 4.5 : null;
}
