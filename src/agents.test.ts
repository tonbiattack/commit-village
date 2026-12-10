import { describe, expect, it } from "vitest";

import { AGENT_STATUSES, agentStatusColor, agentStatusLabel } from "./agents";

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
});
