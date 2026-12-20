import { describe, expect, it } from "vitest";

import {
  AGENT_JOBS,
  AGENT_STATUSES,
  agentJobIcon,
  agentJobLabel,
  agentLifeLabel,
  agentLifeState,
  agentStatusColor,
  agentStatusLabel,
  careerLabel,
  careerProgress,
  xpStep,
} from "./agents";

describe("agents", () => {
  it("labels every status", () => {
    expect(AGENT_STATUSES.map(agentStatusLabel)).toEqual(["作業中", "待機", "休憩中"]);
  });

  it("labels idle as 待機 but does not guess unknown states", () => {
    expect(agentStatusLabel("idle")).toBe("待機");
    expect(agentStatusLabel("something")).toBe("不明");
  });

  it("colors working agents brighter than resting ones", () => {
    expect(agentStatusColor("working")).not.toBe(agentStatusColor("resting"));
    expect(agentStatusColor("unknown")).toBe(agentStatusColor("idle"));
  });

  it("derives life states without presenting silent agents as working", () => {
    const now = 10_000;
    expect(agentLifeState({ status: "working", lastEventAt: now - 10, lastSeenAt: now - 5 }, now)).toBe("working");
    expect(agentLifeState({ status: "resting", lastEventAt: now - 10, lastSeenAt: now }, now)).toBe("resting");
    expect(agentLifeState({ status: "idle", lastEventAt: now - 10, lastSeenAt: now - 10 }, now)).toBe("idle");
    expect(agentLifeState({ status: "working", lastEventAt: 0, lastSeenAt: 0 }, now)).toBe("unknown");
    expect(agentLifeState({ status: "working", lastEventAt: now - 901, lastSeenAt: now - 901 }, now)).toBe("disconnected");
    expect(agentLifeLabel("unknown")).toBe("未接続");
    expect(agentLifeLabel("disconnected")).toBe("応答なし");
  });

  it("labels and icons every job", () => {
    expect(AGENT_JOBS.map(agentJobLabel)).toEqual(["職人", "学者", "探検家"]);
    expect(AGENT_JOBS.map(agentJobIcon)).toEqual(["🔨", "📖", "🧭"]);
    expect(agentJobLabel("wizard")).toBe("職人");
  });
});

describe("villager careers", () => {
  it("mirrors the backend experience curve", () => {
    expect(xpStep(1)).toBe(60);
    expect(xpStep(2)).toBe(240);
    expect(xpStep(20)).toBe(24000);
  });

  it("reports progress through the current level", () => {
    expect(careerProgress(0, 1)).toBe(0);
    expect(careerProgress(30, 1)).toBeCloseTo(0.5);
    expect(careerProgress(60, 2)).toBe(0);
    expect(careerProgress(150, 2)).toBeCloseTo(0.5);
    expect(careerProgress(100000, 20)).toBe(1);
  });

  it("labels career events", () => {
    expect(careerLabel("created")).toBe("村人になった");
    expect(careerLabel("level")).toBe("レベルアップ");
    expect(careerLabel("retired")).toBe("引退");
    expect(careerLabel("custom")).toBe("custom");
  });
});
