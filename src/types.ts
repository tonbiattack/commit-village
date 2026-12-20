export interface Account {
  login: string;
  name: string | null;
  avatarUrl: string | null;
}

export type BuildingKind = "home" | "workshop" | "shop" | "arcade";

export interface EvolutionOption {
  id: string;
  name: string;
  description: string;
  cost: number;
  bonusPercent: number;
}

export interface Evolution {
  tier: number;
  requiredLevel: number;
  chosen: string | null;
  options: EvolutionOption[];
}

export interface Building {
  repositoryId: number;
  owner: string;
  name: string;
  fullName: string;
  language: string | null;
  level: number;
  rewardedCommits: number;
  totalCommits: number;
  lastActivityAt: number | null;
  htmlUrl: string | null;
  private: boolean;
  nextLevelAt: number;
  toNextLevel: number;
  kind: BuildingKind;
  kindManual: boolean;
  /** Custom position, 0..1 of the village length. null = auto layout. */
  position?: number | null;
  evolutions?: Evolution[];
  /** PRs linked from commit messages, newest first. */
  recentPrs?: PrLink[];
}

export interface LocalGitRepo {
  path: string;
  fullName: string;
  remote: string;
  /** -1 when the repository is not tracked by this account yet. */
  repositoryId: number;
  selected: boolean;
}

export interface PrLink {
  number: number;
  url: string;
  message: string;
  authoredAt: number;
}

export interface Wallet {
  gold: number;
  perHour: number;
  lastTickAt: number;
  incomeBonusPercent: number;
}

export interface Achievement {
  id: string;
  name: string;
  description: string;
  target: number;
  progress: number;
  reward: number;
  unlocked: boolean;
  unlockedAt: number | null;
}

export interface DailyBonus {
  gold: number;
  streak: number;
  alreadyClaimed: boolean;
}

export interface DayCount {
  date: string;
  count: number;
}

export interface Stats {
  days: DayCount[];
  today: number;
  week: number;
  month: number;
  total: number;
  prMerges: number;
  issuesClosed: number;
  releases: number;
  activeRepos: number;
}

export interface Totals {
  commitsSeen: number;
  commitsRewarded: number;
  buildings: number;
  events: number;
}

export interface SyncView {
  running: boolean;
  lastSuccessAt: number | null;
  lastError: string | null;
  rateRemaining: number | null;
  rateResetAt: number | null;
  selectedRepositories: number;
  availableRepositories: number;
}

/** One recorded commit / merge / closed issue / release from the last day. */
export interface ActivityEvent {
  key: string;
  kind: string;
  repositoryId: number;
  repository: string;
  number: number | null;
  title: string | null;
  occurredAt: number;
  gold: number;
}

export interface PublicSettings {
  syncIntervalMinutes: number;
  includeBranches: boolean;
  maxReposPerRun: number;
  clickThrough: boolean;
  alwaysOnTop: boolean;
  animations: boolean;
  lowPower: boolean;
  maskPrivate: boolean;
  demoMode: boolean;
  onboardingDone: boolean;
  sound: boolean;
  tokenEffects: boolean;
  chatter: boolean;
  randomEvents: boolean;
  windowHeight: number;
  windowWidth: number;
  appreciation: boolean;
  startHidden: boolean;
  balancePreset: string;
  timeOfDay: string;
  season: string;
  weather: string;
  notifyDailyBonus: boolean;
  notifyLevelUp: boolean;
  notifyQuestReady: boolean;
  notificationPreset: "aggregate" | "important" | "off";
  backupEnabled: boolean;
  backupDir: string;
  backupLastDate: string;
}

export interface Decoration {
  id: string;
  name: string;
  cost: number;
  description: string;
  owned: boolean;
  /** Custom offset, 0..1 of the village length. null = auto layout. */
  position?: number | null;
}

export interface TokenReport {
  login: string;
  /** "classic" | "fine-grained" | "unknown" */
  kind: string;
  scopes: string[];
  readOnly: boolean;
  warnings: string[];
  checkedAt: number;
}

export interface NewRepo {
  id: number;
  fullName: string;
  name: string;
  private: boolean;
  language: string | null;
  pushedAt: number | null;
}

export interface SnapshotBuilding {
  repositoryId: number;
  level: number;
}

export interface Snapshot {
  day: string;
  capturedAt: number;
  commitsSeen: number;
  commitsRewarded: number;
  gold: number;
  buildings: number;
  levels: SnapshotBuilding[];
}

export type AgentStatus = "working" | "idle" | "resting";

/** A villager's profession. Cosmetic; scholars and explorers learn a little faster. */
export type AgentJob = "artisan" | "scholar" | "explorer";

/** One career event, newest first in `Agent.career`. */
export interface CareerEntry {
  id: number;
  kind: "created" | "job" | "renamed" | "retired" | "returned" | "level" | string;
  detail: string;
  at: number;
}

/** A named villager the user registered. Never inferred from commit data. */
export interface PublicHouse {
  name: string;
  level: number;
  commits: number;
  kind: string;
  private: boolean;
}

export interface PublicSnapshot {
  version: number;
  generatedAt: number;
  who: string;
  season: string;
  gold: number;
  totals: { commits: number; buildings: number; levels: number; prMerges: number };
  houses: PublicHouse[];
}

export interface Agent {
  id: number;
  name: string;
  status: AgentStatus;
  repositoryId: number | null;
  /** Recent event density (0..12): higher means the agent has been busy. */
  activity: number;
  lastEventAt: number;
  /** Last time the adapter reported this session; 0 means never observed. */
  lastSeenAt: number;
  /** Profession; cosmetic and chosen by the user. */
  job: AgentJob;
  xp: number;
  level: number;
  /** Non-zero when the villager retired; the row and career stay. */
  retiredAt: number;
  career: CareerEntry[];
}

/** Two villagers who look after the same repository. */
export interface VillagerRelation {
  aId: number;
  aName: string;
  bId: number;
  bName: string;
  repository: string;
  /** 0..100, derived from both villagers' levels and recent activity. */
  affinity: number;
  tier: "acquaintance" | "friends" | "close";
  event: string;
}

/** Per-agent activity summary derived from status changes (seconds). */
export interface AgentStat {
  agentId: number;
  name: string;
  status: AgentStatus;
  sessionsToday: number;
  completionsWeek: number;
  activeToday: number;
  activeWeek: number;
  /** Tokens reported today and this week. 0 for adapters without usage data. */
  tokensToday: number;
  tokensWeek: number;
  /** Working seconds for the last 7 days, oldest first. */
  busy: number[];
}

/** A chronicle entry derived from GitHub activity. */
export interface Story {
  id: number;
  kind: "settle" | "completion" | "festival" | "bugfix" | string;
  title: string;
  detail: string | null;
  count: number;
  firstAt: number;
  lastAt: number;
  repository: string | null;
}

/** Idle roguelike expeditions. */
export interface ExpeditionLogLine {
  at: number;
  text: string;
}

export interface ExpeditionRun {
  id: number;
  destination: string;
  policy: string;
  party: string[];
  status: "running" | "done";
  startedAt: number;
  endsAt: number;
  step: number;
  log: ExpeditionLogLine[];
  outcome: "success" | "failure" | null;
  rewardGold: number | null;
  rewardMaterial: string | null;
  rewardQty: number | null;
}

export interface ExpeditionDestination {
  id: string;
  duration: number;
}

export interface ExpeditionPolicy {
  id: string;
  rewardPercent: number;
  power: number;
}

export interface ExpeditionGear {
  id: string;
  cost: number;
  power: number;
}

export interface ExpeditionState {
  run: ExpeditionRun | null;
  materials: Record<string, number>;
  gear: string[];
  destinations: ExpeditionDestination[];
  policies: ExpeditionPolicy[];
  gearShop: ExpeditionGear[];
}

/** Extra plots bought with gold. */
export interface Land {
  plots: number;
  max: number;
  nextCost: number | null;
}

export interface Facility {
  id: string;
  name: string;
  description: string;
  level: number;
  maxLevel: number;
  nextCost: number | null;
  effectPercent: number;
  nextEffectPercent: number | null;
}

export interface Prestige {
  count: number;
  renown: number;
  multiplier: number;
  gain: number;
  canPrestige: boolean;
  totalCommits: number;
  requiredCommits: number;
}

export interface Village {
  id: number;
  name: string;
  repoCount: number;
  active: boolean;
}

export interface VillageRepo {
  id: number;
  fullName: string;
  villageId: number | null;
}

export interface Backfill {
  status: 'idle' | 'running' | 'done' | 'error';
  total: number;
  done: number;
  commits: number;
  rewarded: number;
  gold: number;
  days: number;
  startedAt: number;
  finishedAt: number | null;
  message: string | null;
}

export type Rarity = 'common' | 'rare' | 'legendary';

export interface RareVillager {
  id: string;
  name: string;
  rarity: Rarity;
  hint: string;
  unlockedAt: number | null;
  source: string | null;
}

export type QuestPeriod = "daily" | "weekly";

export interface Quest {
  id: string;
  title: string;
  period: QuestPeriod;
  periodLabel: string;
  target: number;
  progress: number;
  reward: number;
  claimed: boolean;
  periodKey: string;
}

export interface SeasonalItem {
  id: string;
  name: string;
  description: string;
  count: number;
  lastCollectedAt: number | null;
  today: boolean;
}

export interface Seasonal {
  season: string;
  label: string;
  todayItemId: string;
  collectedToday: boolean;
  items: SeasonalItem[];
}

export interface AgentTool {
  id: string;
  name: string;
  path: string;
  detected: boolean;
  configured: boolean;
  supported: boolean;
  detail: string;
  backup: string | null;
}

export interface AgentToolPreview {
  tool: string;
  path: string;
  before: string;
  after: string;
  changed: boolean;
}

export interface AgentToolTest {
  applied: boolean;
  message: string;
}

export interface LocalRepo {
  id: number;
  path: string;
  repositoryId: number | null;
  repository: string | null;
  enabled: boolean;
  lastCheckedAt: number;
  lastError: string | null;
}

/** One local trade post offer: spend expedition materials, gain gold. */
export interface TradeOffer {
  id: string;
  material: string;
  cost: number;
  gold: number;
  /** Trades left for this offer today. */
  remaining: number;
}

/** A village welcomed from a pasted public snapshot. */
export interface TradeVisitor {
  who: string;
  commits: number;
  at: number;
}

/** Local trade post and visitor souvenirs. Purely local, no server. */
export interface TradeState {
  offers: TradeOffer[];
  visitors: TradeVisitor[];
  visitGold: number;
  visitsRemaining: number;
}

export interface VillageState {
  account: Account | null;
  demo: boolean;
  /** City-wide policy of the active village: none, industry, academy, commerce or ai. */
  specialization: string;
  hasToken: boolean;
  buildings: Building[];
  wallet: Wallet;
  stats: Stats;
  totals: Totals;
  sync: SyncView;
  settings: PublicSettings;
  decorations: string[];
  catalog: Decoration[];
  achievements: Achievement[];
  rare: RareVillager[];
  agents: Agent[];
  relations: VillagerRelation[];
  trade: TradeState;
  agentStats: AgentStat[];
  quests: Quest[];
  prestige: Prestige;
  facilities: Facility[];
  villages: Village[];
  activeVillage: number;
  villageRepositories: VillageRepo[];
  backfill: Backfill | null;
  backfillDays: number;
  localRepos: LocalRepo[];
  agentTools: AgentTool[];
  land: Land;
  seasonal: Seasonal;
  auth: TokenReport | null;
  recentEvents: ActivityEvent[];
  randomEvents: RandomEvent[];
  newRepositories: NewRepo[];
  generatedAt: number;
}

export interface AccountRow extends Account {
  hasToken: boolean;
}

export interface SetupStatus {
  demo: boolean;
  onboardingDone: boolean;
  active: AccountRow | null;
  accounts: AccountRow[];
  hasToken: boolean;
}

export interface RepoOption {
  id: number;
  owner: string;
  name: string;
  fullName: string;
  private: boolean;
  language: string | null;
  pushedAt: number | null;
  selected: boolean;
  available: boolean;
}

export interface SyncReport {
  repositories: number;
  skippedRepositories: number;
  commitsSeen: number;
  commitsRewarded: number;
  eventsRewarded: number;
  gold: number;
  errors: string[];
  rateLimited: boolean;
}


export type RandomEventKind = "merchant" | "chest" | "traveler" | "festival";

/// A short visit that appears at most once at a time. `remainingSeconds` is
/// computed by the backend so the UI can count down without trusting the clock.
export interface RandomEvent {
  id: number;
  kind: RandomEventKind;
  label: string;
  message: string;
  rewardGold: number;
  spawnedAt: number;
  expiresAt: number;
  remainingSeconds: number;
}

export interface ClaimResult {
  kind: string;
  label: string;
  gold: number;
  already: boolean;
  expired: boolean;
}
