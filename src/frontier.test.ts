import { describe, expect, it } from 'vitest';

import { BASE_PLOTS, openPlotCount, plotSpan, totalPlotCount } from './frontier';

const build = (languages: (string | null)[]) =>
  languages.map((language) => ({ language }));

describe('frontier', () => {
  it('keeps two fogged plots when there is only one language', () => {
    expect(openPlotCount(build([]))).toBe(0);
    expect(openPlotCount(build(['TypeScript']))).toBe(0);
    expect(openPlotCount(build([null, '']))).toBe(0);
  });

  it('opens a plot for every additional language, up to two', () => {
    expect(openPlotCount(build(['TypeScript', 'Rust', 'Rust']))).toBe(1);
    expect(openPlotCount(build(['Rust', 'Python', 'Go']))).toBe(2);
    expect(openPlotCount(build(['Rust', 'Go', 'C', 'Zig', 'Lua']))).toBe(2);
  });

  it('ignores case and whitespace when comparing languages', () => {
    expect(openPlotCount(build(['Rust', ' rust ']))).toBe(0);
    expect(openPlotCount(build(['Rust', 'PYTHON']))).toBe(1);
  });

  it('adds the unlocked plots to the two base plots', () => {
    expect(totalPlotCount(build([]))).toBe(BASE_PLOTS);
    expect(totalPlotCount(build(['Rust', 'Go']))).toBe(BASE_PLOTS + 1);
    expect(totalPlotCount(build(['Rust', 'Go', 'C']))).toBe(BASE_PLOTS + 2);
  });

  it('adds purchased land to the plot count', () => {
    expect(totalPlotCount(build([]), 2)).toBe(BASE_PLOTS + 2);
    expect(totalPlotCount(build(['Rust', 'Go']), 4)).toBe(BASE_PLOTS + 5);
  });

  it('computes the span without a trailing gap', () => {
    expect(plotSpan(0)).toBe(0);
    expect(plotSpan(2)).toBe(2 * 72 + 18);
  });
});
