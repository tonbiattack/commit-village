import { describe, expect, it } from "vitest";

import { AGENT_STATUSES, agentStatusColor, agentStatusLabel } from "./agents";

describe("agents", () => {
  it("labels every status", () => {
    expect(AGENT_STATUSES.map(agentStatusLabel)).toEqual(["作業中", "待機", "休憩中"]);
  });

  it("falls back to 待機 for unknown input", () => {
    expect(agentStatusLabel("something")).toBe("待機");
  });

  it("colors working agents brighter than resting ones", () => {
    expect(agentStatusColor("working")).not.toBe(agentStatusColor("resting"));
    expect(agentStatusColor("unknown")).toBe(agentStatusColor("idle"));
  });
});
