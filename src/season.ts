export type Season = 'spring' | 'summer' | 'autumn' | 'winter';

export interface SeasonalTint {
  /** Ground colour to blend toward, or null to keep the palette. */
  grass: number | null;
  /** Tree foliage blend, or null to keep the default greens. */
  foliage: number | null;
  /** True when the village should see falling snow. */
  snow: boolean;
}

/** Japanese seasons by calendar month (1-12). */
export function seasonOf(month: number): Season {
  if (month >= 3 && month <= 5) return 'spring';
  if (month >= 6 && month <= 8) return 'summer';
  if (month >= 9 && month <= 11) return 'autumn';
  return 'winter';
}

export function seasonalTint(season: Season): SeasonalTint {
  switch (season) {
    case 'spring':
      return { grass: 0x6f9a58, foliage: 0x9fc471, snow: false };
    case 'summer':
      return { grass: 0x4d7d44, foliage: 0x2f6a3a, snow: false };
    case 'autumn':
      return { grass: 0x7d8a4a, foliage: 0xc8792f, snow: false };
    case 'winter':
      return { grass: 0x8d9c92, foliage: 0x54705c, snow: true };
  }
}
