import { describe, expect, it } from "vitest";
import { seasonOf, seasonalTint } from "./season";

describe("seasonOf", () => {
  it("maps months to Japanese seasons", () => {
    expect([3, 4, 5].map(seasonOf)).toEqual(["spring", "spring", "spring"]);
    expect([6, 7, 8].map(seasonOf)).toEqual(["summer", "summer", "summer"]);
    expect([9, 10, 11].map(seasonOf)).toEqual(["autumn", "autumn", "autumn"]);
    expect([12, 1, 2].map(seasonOf)).toEqual(["winter", "winter", "winter"]);
  });
});

describe("seasonalTint", () => {
  it("only winter brings snow", () => {
    expect(seasonalTint("winter").snow).toBe(true);
    expect(seasonalTint("summer").snow).toBe(false);
  });

  it("gives every season a distinct grass colour", () => {
    const colours = new Set(
      (["spring", "summer", "autumn", "winter"] as const).map((season) => seasonalTint(season).grass),
    );
    expect(colours.size).toBe(4);
  });
});
