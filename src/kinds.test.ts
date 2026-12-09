import { describe, expect, it } from "vitest";

import { KIND_OPTIONS, kindLabel } from "./kinds";

describe("kinds", () => {
  it("labels every kind", () => {
    expect(kindLabel("home")).toBe("住宅");
    expect(kindLabel("workshop")).toBe("工房");
    expect(kindLabel("shop")).toBe("商店");
    expect(kindLabel("arcade")).toBe("遊技場");
  });

  it("has no duplicate ids", () => {
    const ids = KIND_OPTIONS.map((option) => option.value);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids.length).toBe(4);
  });
});
