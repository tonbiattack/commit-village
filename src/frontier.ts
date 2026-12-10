/**
 * The strip always shows two empty plots at its right end. Every additional
 * programming language among the village's repositories opens one more plot,
 * so adding a repository in a new language literally extends the village.
 */

export const BASE_PLOTS = 2;
export const MAX_OPEN_PLOTS = 2;
export const PLOT_WIDTH = 72;
export const PLOT_GAP = 18;

export interface PlotBuilding {
  language: string | null;
}

/** Plots unlocked by language variety (0..MAX_OPEN_PLOTS). */
export function openPlotCount(buildings: readonly PlotBuilding[]): number {
  const languages = new Set<string>();
  for (const building of buildings) {
    const key = building.language?.trim().toLowerCase();
    if (key) languages.add(key);
  }
  return Math.min(MAX_OPEN_PLOTS, Math.max(0, languages.size - 1));
}

export function totalPlotCount(buildings: readonly PlotBuilding[], purchased = 0): number {
  return BASE_PLOTS + openPlotCount(buildings) + Math.max(0, purchased);
}

/** Total pixel width of `count` plots including the gaps between them. */
export function plotSpan(count: number): number {
  if (count <= 0) return 0;
  return count * (PLOT_WIDTH + PLOT_GAP) - PLOT_GAP;
}
