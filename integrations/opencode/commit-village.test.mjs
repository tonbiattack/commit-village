import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";

import {
  CommitVillage,
  appendEvent,
  buildEvent,
  inboxPath,
  mapEvent,
  repoFromDirectory,
} from "./commit-village.js";

const scratch = mkdtempSync(join(tmpdir(), "commit-village-plugin-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function gitRepo(remote) {
  const dir = mkdtempSync(join(scratch, "repo-"));
  execFileSync("git", ["init", "-q", dir]);
  execFileSync("git", ["-C", dir, "remote", "add", "origin", remote]);
  return dir;
}

test("buildEvent fills the documented shape and a unique id", () => {
  const event = buildEvent({ status: "working", repository: "acme/village", sessionId: "s1", now: 1_700_000_000_000 });
  assert.equal(event.agent, "OpenCode");
  assert.equal(event.status, "working");
  assert.equal(event.repository, "acme/village");
  assert.equal(event.at, 1_700_000_000);
  assert.equal(event.instance, "s1");
  assert.match(event.id, /^OpenCode::s1::working::1700000000::[0-9a-f]{8}$/);

  const again = buildEvent({ status: "working", sessionId: "s1", now: 1_700_000_000_000 });
  assert.notEqual(event.id, again.id);
});

test("buildEvent rejects unknown states", () => {
  assert.throws(() => buildEvent({ status: "sleeping" }), /status must be one of/);
  assert.throws(() => buildEvent({ agent: " ", status: "idle" }), /agent is required/);
});

test("appendEvent writes one JSON line into the inbox", () => {
  const dir = mkdtempSync(join(scratch, "inbox-"));
  const event = buildEvent({ status: "idle", sessionId: "s2", now: 1_700_000_100_000 });
  const path = appendEvent(event, dir);
  assert.equal(path, join(dir, "agent-events.jsonl"));
  assert.deepEqual(JSON.parse(readFileSync(path, "utf8").trim()), event);
});

test("mapEvent maps session events and ignores the rest", () => {
  assert.equal(mapEvent({ type: "session.created" }), "working");
  assert.equal(mapEvent({ type: "session.idle" }), "idle");
  assert.equal(mapEvent({ type: "session.error" }), "resting");
  assert.equal(mapEvent({ type: "session.deleted" }), "resting");
  assert.equal(mapEvent({ type: "message.updated" }), null);
  assert.equal(mapEvent(null), null);
});

test("repoFromDirectory reads owner/repo from the git remote", () => {
  const dir = gitRepo("https://github.com/acme/village.git");
  assert.equal(repoFromDirectory(dir), "acme/village");
  assert.equal(repoFromDirectory(gitRepo("git@github.com:other/repo.git")), "other/repo");
  assert.equal(repoFromDirectory(scratch), null);
  assert.equal(repoFromDirectory(null), null);
});

test("the plugin writes through the APPDATA inbox", async () => {
  const previous = process.env.APPDATA;
  const appData = mkdtempSync(join(scratch, "appdata-"));
  process.env.APPDATA = appData;
  try {
    const dir = gitRepo("https://github.com/acme/village.git");
    const plugin = await CommitVillage({ directory: dir });
    await plugin.event({ event: { type: "session.created", properties: { info: { id: "s3" } } } });
    await plugin.event({ event: { type: "session.idle", properties: { sessionID: "s3" } } });
    await plugin["tool.execute.before"]({ sessionID: "s3" });

    const lines = readFileSync(inboxPath(), "utf8").trim().split("\n").map((line) => JSON.parse(line));
    assert.equal(lines.length, 3);
    assert.deepEqual(lines.map((event) => event.status), ["working", "idle", "working"]);
    assert.ok(lines.every((event) => event.agent === "OpenCode" && event.repository === "acme/village"));
  } finally {
    process.env.APPDATA = previous;
  }
});

test("the plugin never throws when the inbox is unusable", async () => {
  const previous = process.env.APPDATA;
  const file = join(scratch, "not-a-dir");
  writeFileSync(file, "");
  process.env.APPDATA = file;
  try {
    const plugin = await CommitVillage({ directory: scratch });
    await plugin.event({ event: { type: "session.created", properties: { sessionID: "s4" } } });
  } finally {
    process.env.APPDATA = previous;
  }
});
