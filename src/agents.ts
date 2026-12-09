import type { AgentStatus } from "./types";

export const AGENT_STATUSES: AgentStatus[] = ["working", "idle", "resting"];

export function agentStatusLabel(status: AgentStatus | string): string {
  switch (status) {
    case "working":
      return "作業中";
    case "resting":
      return "休憩中";
    default:
      return "待機";
  }
}

const COLORS: Record<string, number> = {
  working: 0x7bd6ff,
  resting: 0xb9a7d6,
  idle: 0xcfd6e0,
};

export function agentStatusColor(status: AgentStatus | string): number {
  return COLORS[status] ?? COLORS.idle;
}
