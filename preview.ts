import { VillageRenderer } from './src/village';
import type { Building, PublicSettings, VillageState } from './src/types';

const phases = ['day', 'dusk', 'night', 'dawn'] as const;
const seasons = ['spring', 'summer', 'autumn', 'winter'] as const;

const allNames = [
  'commit-village',
  'instant-mic',
  'device-warden',
  'sanwa-keypad',
  'portrait-lab',
  'tiny-timer',
  'memo-cards',
  'pixel-garden',
  'note-forge',
  'task-lantern',
  'pocket-farm',
  'moon-reader',
  'garden-notes',
  'tiny-trail',
  'local-clock',
  'paper-crane',
  'byte-orchard',
  'quiet-quill',
  'star-desk',
  'harbor-log',
];
const allKinds: Building['kind'][] = [
  'home', 'workshop', 'shop', 'arcade', 'home', 'workshop', 'shop', 'home',
  'workshop', 'shop', 'home', 'arcade', 'home', 'workshop', 'shop', 'home',
  'workshop', 'home', 'shop', 'arcade',
];

type Stage = 'early' | 'town' | 'city';
const stages: Record<Stage, { count: number; baseLevel: number }> = {
  early: { count: 3, baseLevel: 1 },
  town: { count: 8, baseLevel: 1 },
  city: { count: 20, baseLevel: 4 },
};

function buildSet(stage: Stage): Building[] {
  const { count, baseLevel } = stages[stage];
  return allNames.slice(0, count).map((name, index) => {
    const level = baseLevel + ((index * 3 + 2) % 8);
    return {
      repositoryId: index + 1,
      owner: 'teni2',
      name,
      fullName: `teni2/${name}`,
      language: index % 2 === 0 ? 'TypeScript' : 'Rust',
      level,
      rewardedCommits: level * 3,
      totalCommits: level * 4,
      lastActivityAt: null,
      htmlUrl: null,
      private: index === 5,
      nextLevelAt: level * 4 + 1,
      toNextLevel: 1,
      kind: allKinds[index],
      kindManual: false,
      position: null,
      evolutions: [],
      recentPrs: [],
    };
  });
}

const params = new URLSearchParams(location.search);
const settings: PublicSettings = {
  syncIntervalMinutes: 30,
  includeBranches: false,
  maxReposPerRun: 50,
  clickThrough: false,
  alwaysOnTop: false,
  animations: true,
  lowPower: false,
  maskPrivate: false,
  demoMode: true,
  onboardingDone: true,
  sound: false,
  tokenEffects: false,
  chatter: false,
  randomEvents: false,
  windowHeight: 220,
  windowWidth: 1200,
  appreciation: params.get('appreciation') !== '0',
  startHidden: false,
  balancePreset: 'standard',
  timeOfDay: 'day',
  season: 'spring',
  weather: 'clear',
  notifyDailyBonus: false,
  notifyLevelUp: false,
  notifyQuestReady: false,
  notificationPreset: 'off',
  backupEnabled: false,
  backupDir: '',
  backupLastDate: '',
};

const stageParam = params.get('stage');
const stage: Stage =
  stageParam === 'early' || stageParam === 'city' ? stageParam : 'town';
const buildings = buildSet(stage);
const agentCount = params.get('agents') !== null
  ? Math.max(0, Number(params.get('agents')) || 0)
  : stage === 'early' ? 0 : stage === 'town' ? 2 : 20;
const agentStatus = (index: number): 'working' | 'idle' | 'resting' => {
  if (index % 3 === 0) return 'working';
  if (index % 3 === 1) return 'idle';
  return 'resting';
};

const state = {
  account: { login: 'teni2', name: 'teni2', avatarUrl: null },
  demo: true,
  specialization: 'industry',
  hasToken: false,
  buildings,
  wallet: { gold: 120, lifetimeGold: 400, dailyBonusReady: true, dailyBonusAt: 0 },
  stats: {},
  totals: {
    commitsSeen: stage === 'city' ? 2400 : stage === 'town' ? 320 : 18,
    commitsRewarded: stage === 'city' ? 1800 : stage === 'town' ? 220 : 12,
    goldEarned: 400,
    prMerges: stage === 'city' ? 42 : stage === 'town' ? 6 : 0,
    buildings: buildings.length,
    levels: buildings.reduce((sum, b) => sum + b.level, 0),
  },
  sync: {},
  settings,
  decorations: stage === 'early' ? [] : ['lantern', 'bench', 'tree', 'flowerbed'],
  catalog: [],
  achievements: [],
  rare: [],
  agents: Array.from({ length: agentCount }, (_, index) => ({
    id: index + 1,
    name: `${stage === 'city' ? '住民' : '村人'}${index + 1}`,
    status: agentStatus(index),
    repositoryId: buildings[index % buildings.length]?.repositoryId ?? null,
    activity: 4,
    lastEventAt: Math.floor(Date.now() / 1000) - 30,
    lastSeenAt: Math.floor(Date.now() / 1000) - 30,
    job: index % 3 === 0 ? 'artisan' : index % 3 === 1 ? 'scholar' : 'explorer',
    xp: 10,
    level: 3,
    retiredAt: 0,
    career: [],
  })),
  relations: [],
  trade: {},
  agentStats: [],
  quests: [],
  prestige: {},
  facilities: [],
  villages: [],
  activeVillage: 1,
  villageRepositories: [],
  backfill: null,
  backfillDays: 0,
  localRepos: [],
  agentTools: [],
  land: {
    plots: stage === 'city' ? 6 : 2,
    max: 10,
    nextCost: 50,
  },
  seasonal: { season: 'spring', label: '春', todayItemId: 'sakura', collectedToday: false, items: [] },
  auth: null,
  recentEvents: [],
  randomEvents: [],
  newRepositories: [],
  generatedAt: Date.now(),
} as unknown as VillageState;

const renderer = new VillageRenderer(
  document.getElementById('village') as HTMLElement,
  document.getElementById('scene') as HTMLCanvasElement,
  {
    onSelect: () => {},
    onCollectSeasonal: () => {},
    onRare: () => {},
    onHover: () => {},
    onPlace: () => {},
  },
);

const controls = document.getElementById('controls') as HTMLElement;
for (const phase of phases) {
  const button = document.createElement('button');
  button.textContent = phase;
  button.addEventListener('click', () => {
    settings.timeOfDay = phase;
    renderer.update(state);
  });
  controls.appendChild(button);
}
for (const season of seasons) {
  const button = document.createElement('button');
  button.textContent = season;
  button.addEventListener('click', () => {
    settings.season = season;
    renderer.update(state);
  });
  controls.appendChild(button);
}

void renderer.init().then(() => {
  const phase = params.get('phase');
  if (phase && (phases as readonly string[]).includes(phase)) settings.timeOfDay = phase;
  const season = params.get('season');
  if (season && (seasons as readonly string[]).includes(season)) settings.season = season;
  const weather = params.get('weather');
  if (weather) settings.weather = weather;
  renderer.update(state);
  const activity = params.get('activity');
  if (activity) {
    const kind = (
      ['commit', 'pr_merge', 'issue_closed', 'release'].includes(activity) ? activity : 'commit'
    ) as 'commit' | 'pr_merge' | 'issue_closed' | 'release';
    const count = Math.max(1, Number(params.get('count')) || 1);
    window.setTimeout(() => {
      renderer.playActivity(
        {
          key: `preview-${kind}`,
          kind,
          repositoryId: 1,
          repository: 'teni2/commit-village',
          number: null,
          title: null,
          occurredAt: Math.floor(Date.now() / 1000),
          gold: 10,
        },
        count,
      );
    }, 300);
  }
});
