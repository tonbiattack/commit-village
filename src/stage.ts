export type StageId = "hamlet" | "village" | "town" | "city" | "metropolis" | "megacity";

export interface Stage {
  id: StageId;
  label: string;
  /** Commits required to enter this stage. */
  minCommits: number;
  /** Buildings that appear in the skyline at this stage. */
  skyline: number;
}

export const STAGES: Stage[] = [
  { id: "hamlet", label: "集落", minCommits: 0, skyline: 0 },
  { id: "village", label: "村", minCommits: 100, skyline: 4 },
  { id: "town", label: "町", minCommits: 1000, skyline: 8 },
  { id: "city", label: "都市", minCommits: 5000, skyline: 14 },
  { id: "metropolis", label: "大都市", minCommits: 20000, skyline: 18 },
  { id: "megacity", label: "巨大都市", minCommits: 50000, skyline: 24 },
];

export interface StageProgress {
  stage: Stage;
  next: Stage | null;
  /** 0-100 progress toward the next stage; 100 at the final stage. */
  percent: number;
}

export function stageFor(totalCommits: number): StageProgress {
  const safe = Math.max(0, totalCommits);
  let index = 0;
  for (let i = 0; i < STAGES.length; i += 1) {
    if (safe >= STAGES[i].minCommits) index = i;
  }
  const stage = STAGES[index];
  const next = STAGES[index + 1] ?? null;
  if (!next) return { stage, next: null, percent: 100 };
  const span = next.minCommits - stage.minCommits;
  const done = Math.max(0, safe - stage.minCommits);
  return { stage, next, percent: span <= 0 ? 100 : Math.min(100, Math.round((done / span) * 100)) };
}

/** Remaining commits until the next stage; null at the final stage. */
export function commitsToNext(totalCommits: number): number | null {
  const { next } = stageFor(totalCommits);
  if (!next) return null;
  return Math.max(0, next.minCommits - Math.max(0, totalCommits));
}
