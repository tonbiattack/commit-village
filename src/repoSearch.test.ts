import { describe, expect, it } from "vitest";
import { searchRepositories } from "./repoSearch";

const repos = [
  { id: 1, fullName: "tonbiattack/commit-village" },
  { id: 2, fullName: "tonbiattack/AlphaDefect-Public" },
  { id: 3, fullName: "someone/tea-garden" },
];

describe("searchRepositories", () => {
  it("returns nothing for a blank query", () => {
    expect(searchRepositories(repos, "")).toEqual([]);
    expect(searchRepositories(repos, "   ")).toEqual([]);
  });

  it("matches a case-insensitive part of the full name", () => {
    expect(searchRepositories(repos, "village").map((repo) => repo.id)).toEqual([1]);
    expect(searchRepositories(repos, "alphadefect").map((repo) => repo.id)).toEqual([2]);
  });

  it("requires every whitespace-separated term in any order", () => {
    expect(searchRepositories(repos, "tonbiattack PUBLIC").map((repo) => repo.id)).toEqual([2]);
    expect(searchRepositories(repos, "garden someone").map((repo) => repo.id)).toEqual([3]);
    expect(searchRepositories(repos, "tonbiattack missing")).toEqual([]);
  });
});
