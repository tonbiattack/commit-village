/**
 * Development-only growth sheet (`/growth.html?phase=night`).
 *
 * Renders the real house drawing code at every milestone level so visual
 * changes can be compared side by side without inventing demo data in the
 * product. Not referenced by the app bundle.
 */
import { HOUSE_TIER_LABELS, houseTier } from './house';
import { VillageRenderer } from './village';
import type { Building, VillageState } from './types';

const phase = new URLSearchParams(location.search).get('phase') === 'night' ? 'night' : 'day';
const scene = document.querySelector<HTMLElement>('#scene');
const canvas = document.querySelector<HTMLCanvasElement>('#c');
if (!scene || !canvas) throw new Error('growth sheet needs #scene and #c');

const levels = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const languages = ['typescript', 'python', 'rust', 'go', 'javascript', 'kotlin', 'ruby', 'swift', 'csharp', 'css'];
const buildings = levels.map((level, index) => {
  const width = 58 + level * 3.4;
  return {
    repositoryId: 9100 + index,
    owner: 'demo',
    name: HOUSE_TIER_LABELS[houseTier(level)],
    fullName: `demo/level-${level}`,
    language: languages[index % languages.length],
    level,
    rewardedCommits: level * 8,
    totalCommits: level * 12,
    lastActivityAt: null,
    htmlUrl: null,
    private: false,
    nextLevelAt: level * 10,
    toNextLevel: 4,
    kind: 'house',
    kindManual: false,
    position: (width / 2 + index * (width + 30)) / 1500,
  } as unknown as Building;
});

const state = {
  account: { login: 'demo' },
  demo: true,
  hasToken: false,
  buildings,
  wallet: { gold: 40000, gems: 12 },
  stats: {},
  totals: {},
  sync: {},
  settings: {
    timeOfDay: phase,
    season: 'spring',
    weather: 'clear',
    animations: true,
    lowPower: false,
    clickThrough: false,
  },
  decorations: [],
  catalog: [],
  achievements: [],
  rare: [],
  agents: [],
  agentStats: [],
  quests: [],
  prestige: {},
  facilities: [],
  villages: [],
  activeVillage: 0,
  villageRepositories: [],
  backfill: null,
  backfillDays: 0,
  localRepos: [],
  agentTools: [],
  land: { plots: 0 },
  seasonal: { items: [], collected: [], event: null },
  auth: null,
  recentEvents: [],
  newRepositories: [],
  generatedAt: Date.now(),
} as unknown as VillageState;

const renderer = new VillageRenderer(scene, canvas, {
  onSelect() {},
  onCollectSeasonal() {},
  onRare() {},
  onHover() {},
  onPlace() {},
});

await renderer.init();
renderer.update(state);
document.title = `growth sheet (${phase})`;


