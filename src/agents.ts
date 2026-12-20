import type { Agent, AgentJob, AgentStatus, CareerEntry } from "./types";

export const AGENT_STATUSES: AgentStatus[] = ["working", "idle", "resting"];

/** How long a silent agent keeps a live-looking presence before it looks away. */
export const AGENT_STALE_SECS = 900;
/** A fresh signal is recent enough to mean the adapter is actually running. */
export const AGENT_LIVE_SECS = 120;

export type AgentLifeState = "working" | "resting" | "idle" | "unknown" | "disconnected";

/**
 * Derives the visible life state from what the adapter reported and how long
 * ago it reported it. Missing/stale signals are never shown as live work.
 */
export function agentLifeState(
  agent: Pick<Agent, "status" | "lastEventAt" | "lastSeenAt">,
  nowSec: number,
): AgentLifeState {
  const seen = Math.max(agent.lastEventAt ?? 0, agent.lastSeenAt ?? 0);
  if (seen <= 0) return "unknown";
  if (nowSec - seen > AGENT_STALE_SECS) return "disconnected";
  if (agent.status === "working") return "working";
  if (agent.status === "resting") return "resting";
  if (agent.status === "idle") return "idle";
  return "unknown";
}

export function agentLifeLabel(state: AgentLifeState): string {
  switch (state) {
    case "working":
      return "作業中";
    case "resting":
      return "休憩中";
    case "idle":
      return "待機";
    case "disconnected":
      return "応答なし";
    default:
      return "未接続";
  }
}

export function agentStatusLabel(status: AgentStatus | string): string {
  switch (status) {
    case "working":
      return "作業中";
    case "resting":
      return "休憩中";
    case "idle":
      return "待機";
    default:
      // Never present an unknown state as if it were idle.
      return "不明";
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

export const AGENT_JOBS: AgentJob[] = ["artisan", "scholar", "explorer"];

export function agentJobLabel(job: AgentJob | string): string {
  switch (job) {
    case "scholar":
      return "学者";
    case "explorer":
      return "探検家";
    case "artisan":
      return "職人";
    default:
      return "職人";
  }
}

export function agentJobIcon(job: AgentJob | string): string {
  switch (job) {
    case "scholar":
      return "📖";
    case "explorer":
      return "🧭";
    default:
      return "🔨";
  }
}

/** Experience needed to leave a level. Mirrors `villagers::xp_step`. */
export function xpStep(level: number): number {
  return 60 * level * level;
}

/** Progress through the current level, 0..1. Max level is always full. */
export function careerProgress(xp: number, level: number): number {
  if (level >= 20) return 1;
  const base = level <= 1 ? 0 : xpStep(level - 1);
  const next = xpStep(level);
  return Math.max(0, Math.min(1, (xp - base) / (next - base)));
}

export function careerLabel(kind: CareerEntry["kind"]): string {
  switch (kind) {
    case "created":
      return "村人になった";
    case "job":
      return "転職";
    case "renamed":
      return "改名";
    case "retired":
      return "引退";
    case "returned":
      return "復帰";
    case "level":
      return "レベルアップ";
    default:
      return kind;
  }
}
