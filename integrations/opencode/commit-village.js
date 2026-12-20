// Commit Village adapter for OpenCode.
//
// Install by copying this file to:  <opencode config>/plugin/commit-village.js
// (On Windows that is usually %USERPROFILE%\.config\opencode\plugin\.)
//
// It appends one JSON line per state change to Commit Village's local inbox.
// Nothing is uploaded anywhere; the payload stays on this machine.
//
// States: working (a tool is about to run), idle (the session finished a turn),
// resting (the session ended or failed).

import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { appendFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";

export const STATUSES = ["working", "idle", "resting"];
export const APP_DIR = "dev.tonbiattack.commit-village";

export function inboxPath(dataDir) {
  const dir = dataDir || (process.env.APPDATA && join(process.env.APPDATA, APP_DIR));
  if (!dir) {
    throw new Error("cannot locate Commit Village data dir; set APPDATA or pass dataDir");
  }
  return join(dir, "agent-events.jsonl");
}

export function repoFromDirectory(directory) {
  if (!directory) return null;
  try {
    const remote = execFileSync("git", ["-C", directory, "remote", "get-url", "origin"], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
    const match = remote.match(/github\.com[:/]([^/]+)\/(.+?)(?:\.git)?\/?$/);
    return match ? `${match[1]}/${match[2]}` : null;
  } catch {
    return null;
  }
}

export function buildEvent({ agent = "OpenCode", status, repository, sessionId, now = Date.now() }) {
  if (!agent || !agent.trim()) throw new Error("agent is required");
  if (!STATUSES.includes(status)) {
    throw new Error(`status must be one of ${STATUSES.join(", ")} (got ${status})`);
  }
  const at = Math.floor(now / 1000);
  const event = {
    id: `${agent}::${sessionId || "default"}::${status}::${at}::${randomUUID().slice(0, 8)}`,
    agent,
    status,
    at,
  };
  if (sessionId) event.instance = sessionId;
  if (repository) event.repository = repository;
  return event;
}

export function appendEvent(event, dataDir) {
  const path = inboxPath(dataDir);
  mkdirSync(dirname(path), { recursive: true });
  appendFileSync(path, `${JSON.stringify(event)}\n`, "utf8");
  return path;
}

export function mapEvent(event) {
  switch (event && event.type) {
    case "session.created":
      return "working";
    case "session.idle":
      return "idle";
    case "session.error":
      return "resting";
    case "session.deleted":
      return "resting";
    default:
      return null;
  }
}

export const CommitVillage = async ({ directory } = {}) => {
  const repository = repoFromDirectory(directory);
  const emit = (status, sessionId) => {
    try {
      appendEvent(buildEvent({ status, repository, sessionId }));
    } catch {
      // The village is a nicety: never fail the agent because of it.
    }
  };

  return {
    event: async ({ event }) => {
      const status = mapEvent(event);
      if (!status) return;
      const props = (event && event.properties) || {};
      emit(status, props.sessionID || (props.info && props.info.id));
    },
    "tool.execute.before": async (input) => {
      emit("working", input && input.sessionID);
    },
  };
};
