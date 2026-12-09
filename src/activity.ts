import type { ActivityEvent } from "./types";

/** How old an event may be and still get an animation. */
export const ACTIVITY_MAX_AGE_SECONDS = 15 * 60;
/** At most this many animations per sync, so a backlog cannot flood the village. */
export const ACTIVITY_MAX_PER_SYNC = 3;
/** Remembered keys are pruned to this size to keep the set bounded. */
const SEEN_LIMIT = 200;

export interface PickedActivity {
  /** Events to animate, newest first. */
  fresh: ActivityEvent[];
  /** Keys seen so far, to pass in on the next call. */
  seen: Set<string>;
}

/**
 * Chooses which activity is worth animating.
 *
 * The first call never animates: it only records the baseline, so a fresh
 * launch (or the first big sync of an account) does not replay days of
 * history. Later calls animate only events that are new *and* recent, capped
 * so a burst of commits produces a few animations instead of dozens.
 */
export function pickNewActivity(
  events: ActivityEvent[],
  seen: Set<string> | null,
  now: number,
  maxAgeSeconds = ACTIVITY_MAX_AGE_SECONDS,
  cap = ACTIVITY_MAX_PER_SYNC,
): PickedActivity {
  const nextSeen = new Set(seen ?? []);
  for (const event of events) nextSeen.add(event.key);

  if (seen === null) {
    return { fresh: [], seen: prune(nextSeen, events) };
  }

  const fresh = events
    .filter((event) => !seen.has(event.key))
    .filter((event) => now - event.occurredAt <= maxAgeSeconds)
    .sort((a, b) => b.occurredAt - a.occurredAt)
    .slice(0, Math.max(0, cap));

  return { fresh, seen: prune(nextSeen, events) };
}

function prune(seen: Set<string>, events: ActivityEvent[]): Set<string> {
  if (seen.size <= SEEN_LIMIT) return seen;
  const kept = new Set<string>();
  for (const event of events.slice(0, SEEN_LIMIT)) kept.add(event.key);
  return kept;
}
