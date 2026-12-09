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

  it("caps a burst so the village does not flood", () => {
    const now = 1_000_000;
    const events = Array.from({ length: 12 }, (_, index) => event(`e${index}`, now - index));
    const picked = pickNewActivity(events, new Set(), now);
    expect(picked.fresh).toHaveLength(ACTIVITY_MAX_PER_SYNC);
    expect(picked.fresh.map((item) => item.key)).toEqual(["e0", "e1", "e2"]);
  });

  it("does not repeat an event that was already animated", () => {
    const now = 1_000_000;
    const events = [event("a", now)];
    const first = pickNewActivity(events, null, now);
    const second = pickNewActivity(events, first.seen, now);
    expect(second.fresh).toEqual([]);
  });
});
