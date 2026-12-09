import { describe, expect, it } from "vitest";

import { LANDMARKS, commitsToNextLandmark, unlockedLandmarks } from "./landmarks";

describe("unlockedLandmarks", () => {
  it("unlocks nothing in a young village", () => {
    expect(unlockedLandmarks(0)).toEqual([]);
    expect(unlockedLandmarks(499)).toEqual([]);
  });

  it("unlocks exactly at each threshold", () => {
    expect(unlockedLandmarks(500).map((item) => item.id)).toEqual(["library"]);
    expect(unlockedLandmarks(1999).map((item) => item.id)).toEqual(["library"]);
    expect(unlockedLandmarks(2000).map((item) => item.id)).toEqual(["library", "observatory"]);
    expect(unlockedLandmarks(5000).map((item) => item.id)).toEqual([
      "library",
      "observatory",
      "castle",
    ]);
  });

  it("clamps negative and fractional input", () => {
    expect(unlockedLandmarks(-10)).toEqual([]);
    expect(unlockedLandmarks(500.9).map((item) => item.id)).toEqual(["library"]);
  });

  it("keeps thresholds ordered", () => {
    const thresholds = LANDMARKS.map((item) => item.threshold);
    expect(thresholds).toEqual([...thresholds].sort((a, b) => a - b));
  });
});

describe("commitsToNextLandmark", () => {
  it("counts down to the next landmark", () => {
    expect(commitsToNextLandmark(0)).toBe(500);
    expect(commitsToNextLandmark(499)).toBe(1);
    expect(commitsToNextLandmark(500)).toBe(1500);
    expect(commitsToNextLandmark(2500)).toBe(2500);
  });

  it("returns null once every landmark is built", () => {
    expect(commitsToNextLandmark(5000)).toBeNull();
    expect(commitsToNextLandmark(9999)).toBeNull();
  });
});
