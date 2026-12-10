import { describe, expect, it } from 'vitest';

import { postcardText, shareCaption } from './share';

const base = {
  login: 'tonbiattack',
  demo: false,
  buildingCount: 12,
  gold: 34859,
  totalCommits: 991,
  rareCount: 3,
  seasonLabel: '冬',
};

describe('shareCaption', () => {
  it('names the stage and totals', () => {
    const text = shareCaption(base);
    expect(text).toContain('@tonbiattack の村');
    expect(text).toContain('累計 991コミット');
    expect(text).toContain('レア村人 3人');
    expect(text).toContain('#CommitVillage');
  });

  it('falls back to demo wording and hides zero rare villagers', () => {
    const text = shareCaption({ ...base, demo: true, login: null, rareCount: 0 });
    expect(text).toContain('デモの村');
    expect(text).not.toContain('レア村人');
  });
});

describe('postcardText', () => {
  it('keeps the header deterministic', () => {
    const text = postcardText(base, new Date(2026, 11, 10));
    expect(text.title).toBe('Commit Village — @tonbiattack の村');
    expect(text.subtitle).toBe('村 ・ 2026/12/10 ・ 冬');
    expect(text.facts).toContain('建物 12棟');
    expect(text.facts).toContain('レア村人 3人');
  });

  it('drops an empty season', () => {
    const text = postcardText({ ...base, seasonLabel: '' }, new Date(2026, 0, 2));
    expect(text.subtitle).toBe('村 ・ 2026/01/02');
  });
});
