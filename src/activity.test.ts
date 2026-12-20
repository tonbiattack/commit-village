import { describe, expect, it } from "vitest";
import { ACTIVITY_MAX_PER_SYNC, pickNewActivity } from "./activity";
import type { ActivityEvent } from "./types";

function event(key: string, occurredAt: number, kind = "commit"): ActivityEvent {
  return {
    key,
    kind,
    repositoryId: 1,
    repository: "alice/village",
    number: null,
    title: null,
    occurredAt,
    gold: 10,
  };
}

describe("pickNewActivity", () => {
  it("records the baseline on the first call without animating", () => {
    const now = 1_000_000;
    const events = [event("a", now - 10), event("b", now)];
    const picked = pickNewActivity(events, null, now);
    expect(picked.fresh).toEqual([]);
    expect(picked.seen.has("a")).toBe(true);
    expect(picked.seen.has("b")).toBe(true);
  });

  it("animates only unseen and recent events", () => {
    const now = 1_000_000;
    const seen = new Set(["old"]);
    const events = [
      event("old", now),
      event("stale", now - 3600),
      event("fresh", now - 20),
      event("newer", now - 5, "pr_merge"),
    ];
    const picked = pickNewActivity(events, seen, now);
    expect(picked.fresh.map((item) => item.key)).toEqual(["newer", "fresh"]);
  });

  it("groups a burst into one counted animation", () => {
    const now = 1_000_000;
    const events = Array.from({ length: 12 }, (_, index) => event(`e${index}`, now - index));
    const picked = pickNewActivity(events, new Set(), now);
    expect(picked.batches).toHaveLength(1);
    expect(picked.batches[0].count).toBe(12);
    expect(picked.batches[0].latest.key).toBe("e0");
    expect(picked.fresh).toHaveLength(1);
  });

  it("caps distinct groups, not the events inside them", () => {
    const now = 1_000_000;
    const events = Array.from({ length: 12 }, (_, index) => ({
      ...event(`e${index}`, now - index),
      repositoryId: (index % 4) + 1,
    }));
    const picked = pickNewActivity(events, new Set(), now);
    expect(picked.batches).toHaveLength(ACTIVITY_MAX_PER_SYNC);
    expect(picked.batches.map((batch) => batch.repositoryId)).toEqual([1, 2, 3]);
    // Four groups of three are present; the first three groups are kept whole,
    // so the cap limits animations, not the counted events.
    expect(picked.batches.reduce((sum, batch) => sum + batch.count, 0)).toBe(9);
  });

  it("keeps commits, merges and releases in separate batches on one house", () => {
    const now = 1_000_000;
    const events = [
      event("commit-a", now, "commit"),
      event("commit-b", now - 1, "commit"),
      event("merge-a", now - 2, "pr_merge"),
      event("release-a", now - 3, "release"),
    ];
    const picked = pickNewActivity(events, new Set(), now);
    expect(picked.batches.map((batch) => [batch.kind, batch.count])).toEqual([
      ["commit", 2],
      ["pr_merge", 1],
      ["release", 1],
    ]);
  });

  it("does not repeat an event that was already animated", () => {
    const now = 1_000_000;
    const events = [event("a", now)];
    const first = pickNewActivity(events, null, now);
    const second = pickNewActivity(events, first.seen, now);
    expect(second.fresh).toEqual([]);
  });
});
