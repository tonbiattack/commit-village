import { describe, expect, it } from 'vitest';

import { compactNumber, dayPhase, formatTokens, languageKey, levelProgress, relativeTime, truncate } from './format';

describe('compactNumber', () => {
  it('keeps small numbers exact', () => {
    expect(compactNumber(0)).toBe('0');
    expect(compactNumber(999)).toBe('999');
  });

  it('uses k and 万', () => {
    expect(compactNumber(1200)).toBe('1.2k');
    expect(compactNumber(12_000)).toBe('1.2万');
    expect(compactNumber(250_000)).toBe('25万');
  });
});

describe('relativeTime', () => {
  const now = 1_700_000_000;
  it('describes recent activity', () => {
    expect(relativeTime(now, now)).toBe('たった今');
    expect(relativeTime(now - 120, now)).toBe('2分前');
    expect(relativeTime(now - 7200, now)).toBe('2時間前');
    expect(relativeTime(null, now)).toBe('まだ');
  });
});

describe('levelProgress', () => {
  it('clamps between 0 and 1', () => {
    expect(levelProgress(1, 0)).toBe(0);
    expect(levelProgress(1, 4)).toBeCloseTo(3 / 9);
    expect(levelProgress(1, 10)).toBe(1);
    expect(levelProgress(5, 1000)).toBe(1);
  });
});

describe('dayPhase', () => {
  it('maps hours to phases', () => {
    expect(dayPhase(2)).toBe('night');
    expect(dayPhase(7)).toBe('dawn');
    expect(dayPhase(12)).toBe('day');
    expect(dayPhase(19)).toBe('dusk');
  });
});

describe('languageKey', () => {
  it('normalizes language names', () => {
    expect(languageKey('TypeScript')).toBe('typescript');
    expect(languageKey('C#')).toBe('csharp');
    expect(languageKey(null)).toBe('other');
    expect(languageKey('Brainfuck')).toBe('other');
  });
});

describe('truncate', () => {
  it('adds an ellipsis', () => {
    expect(truncate('commit-village', 6)).toBe('commi…');
    expect(truncate('short', 10)).toBe('short');
  });
});

describe('formatTokens', () => {
  it('uses compact units', () => {
    expect(formatTokens(0)).toBe('0');
    expect(formatTokens(950)).toBe('950');
    expect(formatTokens(1_200)).toBe('1.2k');
    expect(formatTokens(12_000)).toBe('12k');
    expect(formatTokens(1_400_000)).toBe('1.4M');
    expect(formatTokens(-5)).toBe('0');
  });
});
