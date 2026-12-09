/**
 * Rare landmarks that only appear once the village has a long history.
 *
 * They are deliberately not tied to a single repository: a tracked total of
 * commits is the one number that keeps growing even when the set of
 * repositories changes, so it reads as the age of the whole village.
 */
export type LandmarkId = "library" | "observatory" | "castle";

export interface Landmark {
  id: LandmarkId;
  name: string;
  /** Tracked commits needed before the landmark is built. */
  threshold: number;
}

export const LANDMARKS: readonly Landmark[] = [
  { id: "library", name: "図書館", threshold: 500 },
  { id: "observatory", name: "天文台", threshold: 2000 },
  { id: "castle", name: "城", threshold: 5000 },
];

export function unlockedLandmarks(totalCommits: number): Landmark[] {
  const total = Math.max(0, Math.floor(totalCommits));
  return LANDMARKS.filter((landmark) => total >= landmark.threshold);
}

/** How many more commits the next landmark needs, or null at the last one. */
export function commitsToNextLandmark(totalCommits: number): number | null {
  const total = Math.max(0, Math.floor(totalCommits));
  const next = LANDMARKS.find((landmark) => total < landmark.threshold);
  return next ? next.threshold - total : null;
}
