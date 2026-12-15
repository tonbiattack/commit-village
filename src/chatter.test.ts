import { describe, expect, it } from "vitest";

import {
  bubbleDuration,
  celebrationLine,
  chatterDelay,
  completionLine,
  eventLine,
  maxChatterBubbles,
  pairExchange,
  greetingLine,
  soloLine,
  type ChatterAgent,
  type ChatterScene,
} from "./chatter";

const agent: ChatterAgent = {
  name: "Claude",
  job: "scholar",
  level: 6,
  mood: "work",
  tokensToday: 0,
};

const scene: ChatterScene = {
  season: "autumn",
  weather: "clear",
  phase: "day",
  specialization: "academy",
  eventKind: null,
};

function sequence(values: number[]): () => number {
  let index = 0;
  return () => values[index++ % values.length] ?? 0;
}

describe("chatter", () => {
  it("greets with a job- and time-aware line", () => {
    expect(greetingLine("scholar", "night", sequence([0.4, 0]))).toBe("ちょうどいい本を見つけたんだ");
    expect(greetingLine("artisan", "night", sequence([0.4, 0.5]))).toBe("この村の看板はまかせて");
    expect(greetingLine("unknown", "night", sequence([0.6, 0]))).toBe("夜風が気持ちいいね");
    for (const job of ["artisan", "scholar", "explorer", "unknown"]) {
      for (const phase of ["dawn", "day", "dusk", "night"]) {
        const line = greetingLine(job, phase, () => 0.2);
        expect(line.length).toBeGreaterThan(0);
        expect(line.length).toBeLessThan(30);
      }
    }
  });

  it("always produces a short line for every mood", () => {
    for (const mood of ["work", "wait", "rest", "unknown"]) {
      const line = soloLine({ ...agent, mood }, scene, new Set(), sequence([0.1]));
      expect(line.length).toBeGreaterThan(0);
      expect(line.length).toBeLessThan(30);
    }
  });

  it("uses the job and the current scene", () => {
    const lines = new Set<string>();
    for (let i = 0; i < 60; i += 1) {
      lines.add(soloLine(agent, scene, new Set(), Math.random));
    }
    expect([...lines].some((line) => line.includes("本") || line.includes("説") || line.includes("ページ"))).toBe(
      true,
    );
    expect([...lines].some((line) => line.includes("塔") || line.includes("秋") || line.includes("実り"))).toBe(true);
  });

  it("avoids recently used lines when fresh ones exist", () => {
    const recent = new Set<string>();
    const first = soloLine(agent, scene, recent, () => 0);
    const second = soloLine(agent, scene, recent, () => 0);
    expect(first.length).toBeGreaterThan(0);
    expect(second.length).toBeGreaterThan(0);
    expect(second).not.toBe(first);
  });

  it("builds a two-sided exchange with different lines", () => {
    const exchange = pairExchange("friends", agent, { ...agent, name: "Codex" }, scene, new Set(), () => 0.2);
    expect(exchange.a.length).toBeGreaterThan(0);
    expect(exchange.b.length).toBeGreaterThan(0);
    expect(exchange.a).not.toBe(exchange.b);
  });

  it("prefers a shared profession when both villagers share one", () => {
    const exchange = pairExchange(
      "acquaintance",
      { ...agent, job: "artisan" },
      { ...agent, name: "Codex", job: "artisan" },
      scene,
      new Set(),
      () => 0.9,
    );
    expect(exchange.a.length).toBeGreaterThan(0);
    expect(exchange.b.length).toBeGreaterThan(0);
  });

  it("mentions an active visitor", () => {
    for (const kind of ["merchant", "chest", "traveler", "festival"]) {
      expect(eventLine(kind, new Set(), () => 0).length).toBeGreaterThan(0);
    }
    expect(eventLine("unknown", new Set())).toBe("");
  });

  it("celebrates a level and a completed turn", () => {
    expect(celebrationLine("scholar", () => 0).length).toBeGreaterThan(0);
    expect(completionLine("artisan", () => 0).length).toBeGreaterThan(0);
  });

  it("keeps low power quiet and uncluttered", () => {
    expect(chatterDelay(4, false, () => 0)).toBeGreaterThanOrEqual(10);
    expect(chatterDelay(4, false, () => 0.999)).toBeLessThan(19);
    expect(chatterDelay(4, true, () => 0)).toBeGreaterThanOrEqual(30);
    expect(chatterDelay(0, false)).toBe(60);
    expect(maxChatterBubbles(false)).toBe(3);
    expect(maxChatterBubbles(true)).toBe(1);
  });

  it("scales bubble lifetime with the line length within bounds", () => {
    expect(bubbleDuration("はい")).toBeGreaterThanOrEqual(2.8);
    expect(bubbleDuration("も".repeat(60))).toBeLessThanOrEqual(4.8);
    expect(bubbleDuration("も".repeat(20))).toBeGreaterThan(bubbleDuration("はい"));
  });
});
