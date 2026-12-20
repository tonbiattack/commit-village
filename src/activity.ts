import type { ActivityEvent } from "./types";

/** How old an event may be and still get an animation. */
export const ACTIVITY_MAX_AGE_SECONDS = 15 * 60;
/** At most this many animations per sync, so a backlog cannot flood the village. */
export const ACTIVITY_MAX_PER_SYNC = 3;
/** Remembered keys are pruned to this size to keep the set bounded. */
const SEEN_LIMIT = 200;

export interface ActivityBatch {
  repositoryId: number;
  kind: ActivityEvent["kind"];
  /** How many fresh events this one animation stands for (1 or more). */
  count: number;
  /** Newest event in the batch, used for timing and house lookup. */
  latest: ActivityEvent;
}

export interface PickedActivity {
  /** One representative event per batch, newest batch first. */
  fresh: ActivityEvent[];
  /** Batched animations, newest first and capped by distinct groups. */
  batches: ActivityBatch[];
  /** Keys seen so far, to pass in on the next call. */
  seen: Set<string>;
}

/**
 * Chooses which activity is worth animating.
 *
 * The first call never animates: it only records the baseline, so a fresh
 * launch (or the first big sync of an account) does not replay days of
 * history. Later calls group new, recent events by repository and kind, so a
 * burst of twenty commits plays one "commit x20" animation instead of twenty.
 * The cap applies to the number of distinct animations, never to the counted
 * events, so a busy sync is summarised rather than silently dropped.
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
    return { fresh: [], batches: [], seen: prune(nextSeen, events) };
  }

  const recent = events
    .filter((event) => !seen.has(event.key))
    .filter((event) => now - event.occurredAt <= maxAgeSeconds)
    .sort((a, b) => b.occurredAt - a.occurredAt);

  const groups = new Map<string, ActivityBatch>();
  for (const event of recent) {
    const key = `${event.repositoryId}:${event.kind}`;
    const existing = groups.get(key);
    if (existing) {
      existing.count += 1;
    } else {
      groups.set(key, {
        repositoryId: event.repositoryId,
        kind: event.kind,
        count: 1,
        latest: event,
      });
    }
  }
  const batches = [...groups.values()].slice(0, Math.max(0, cap));
  return {
    fresh: batches.map((batch) => batch.latest),
    batches,
    seen: prune(nextSeen, events),
  };
}

function prune(seen: Set<string>, events: ActivityEvent[]): Set<string> {
  if (seen.size <= SEEN_LIMIT) return seen;
  const kept = new Set<string>();
  for (const event of events.slice(0, SEEN_LIMIT)) kept.add(event.key);
  return kept;
}
