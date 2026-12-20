import 'pixi.js/unsafe-eval';
import { Application, Container, Graphics, Rectangle, Text } from 'pixi.js';

import { dayPhase, languageKey, truncate, type DayPhase } from './format';
import { type SceneryWeather } from './scenery';
import { resolveScenery, sceneSignature } from './sceneSignature';
import { seasonOf, seasonalTint, type Season, type SeasonalTint } from './season';
import { BASE_PLOTS, openPlotCount, PLOT_GAP, PLOT_WIDTH, plotSpan, totalPlotCount } from './frontier';
import { unlockedLandmarks } from './landmarks';
import { landscapeForState, landscapePlan, type LandscapePlan } from './landscape';
import { agentLifeState, agentStatusColor } from './agents';
import { villagerLook, type VillagerLook } from './appearance';
import { houseMilestones, houseTier, houseWindowCount, type HouseTier } from './house';
import {
  bubbleDuration,
  celebrationLine,
  chatterDelay,
  completionLine,
  eventLine,
  greetingLine,
  maxChatterBubbles,
  pairExchange,
  soloLine,
  type ChatterAgent,
  type ChatterScene,
} from './chatter';
import { ambientRules, petLine, petPause, type AmbientKind, type AmbientRule } from './life';
import {
  ambientInterval,
  completionBurst,
  effectsAllowed,
  sparkInterval,
  villagerMood,
  type VillagerMood,
} from './villagerFx';
import type { ActivityEvent, Agent, Building, RareVillager, VillageState } from './types';

interface Villager {
  node: Container;
  homeX: number;
  baseY: number;
  phase: number;
  speed: number;
  range: number;
}

const RARITY_COLORS: Record<RareVillager['rarity'], number> = {
  common: 0xb9c6b4,
  rare: 0x6fb3e8,
  legendary: 0xe9b949,
};

interface RareSprite {
  node: Container;
  art: Container;
  baseY: number;
  x: number;
  dir: number;
  speed: number;
  phase: number;
}

interface AgentSprite {
  node: Container;
  homeX: number;
  /** Standing spot in front of the house for working / resting. */
  workX: number;
  restX: number;
  targetX: number;
  groundY: number;
  baseY: number;
  phase: number;
  working: boolean;
  resting: boolean;
  id: number;
  status: string;
  mood: VillagerMood;
  activity: number;
  level: number;
  sparkTimer: number;
  ambientTimer: number;
  laptop: Container | null;
  /** Distance from the sprite origin to the bottom of its speech bubble. */
  bubbleLift: number;
}

/** Villager name plates sit above the hats; bubbles float above the plate. */
const AGENT_BUBBLE_LIFT = 54;
/** More agents than this are aggregated rather than drawn individually. */
const MAX_AGENT_SPRITES = 40;

interface HouseEntry {
  building: Building;
  node: Container;
  x: number;
  width: number;
}

interface VillageCallbacks {
  onSelect(building: Building): void;
  onCollectSeasonal(): void;
  onRare(villager: RareVillager): void;
  onHover(building: Building | null, clientX: number, clientY: number): void;
  onPlace(kind: 'building' | 'decoration', refId: string, x: number): void;
}

interface Spark {
  node: Graphics;
  vx: number;
  vy: number;
  life: number;
  maxLife: number;
  spin: number;
  gravity?: number;
}

interface Actor {
  node: Container;
  age: number;
  duration: number;
  update: (age: number) => void;
  /** Keep the node alive after the animation (used for the house bounce). */
  persist?: boolean;
}

/** A speech bubble, anchored to a villager by id so a rebuild keeps it alive. */
interface Bubble {
  node: Container;
  agentId: number;
  age: number;
  duration: number;
  /** Horizontal correction when the bubble would leave the scene. */
  offsetX: number;
}

interface AmbientCreature {
  kind: AmbientKind;
  node: Container;
  age: number;
  life: number;
  originX: number;
  originY: number;
  phase: number;
  dir: number;
  speed: number;
  drift: number;
}

interface PetBubble {
  node: Container;
  age: number;
  duration: number;
  offsetX: number;
}

interface VillagePet {
  node: Container;
  art: Container;
  tail: Graphics;
  x: number;
  targetX: number;
  dir: number;
  walking: boolean;
  pause: number;
  hop: number;
}

type Palette = {
  top: number;
  skyMid: number;
  horizon: number;
  ground: number;
  groundDark: number;
  lit: boolean;
  hillFar: number;
  hillNear: number;
  townWall: number;
  townWallAlt: number;
  townRoof: number;
  townRoofAlt: number;
  towerWall: number;
  towerRoof: number;
  quay: number;
  quayDark: number;
  quayLine: number;
  water: number;
  waterDeep: number;
  waterLight: number;
  window: number;
  windowDim: number;
};

const PALETTES: Record<DayPhase, Palette> = {
  night: {
    top: 0x080e24, skyMid: 0x121c3c, horizon: 0x2c3f68, ground: 0x1b2a22, groundDark: 0x141f1a, lit: true,
    hillFar: 0x1a2745, hillNear: 0x131d34, townWall: 0x1f2c49, townWallAlt: 0x253556,
    townRoof: 0x111a2e, townRoofAlt: 0x2b3a52, towerWall: 0x354464, towerRoof: 0x131c30,
    quay: 0x2a3044, quayDark: 0x1b2031, quayLine: 0x3b445c,
    water: 0x0b1732, waterDeep: 0x060d1f, waterLight: 0x8ea4d2,
    window: 0xffd68a, windowDim: 0x2a3854,
  },
  dawn: {
    top: 0x34406f, skyMid: 0x7e6789, horizon: 0xf5bf8d, ground: 0x3a5136, groundDark: 0x2b3d2a, lit: true,
    hillFar: 0x4b5673, hillNear: 0x3c475e, townWall: 0x5d5a73, townWallAlt: 0x6d647b,
    townRoof: 0x3a3349, townRoofAlt: 0x5e4640, towerWall: 0x8f7d88, towerRoof: 0x40384f,
    quay: 0x8d7f86, quayDark: 0x655b6b, quayLine: 0xa8999f,
    water: 0x4b5879, waterDeep: 0x293252, waterLight: 0xf5c09a,
    window: 0xffe2a6, windowDim: 0x5a5570,
  },
  day: {
    top: 0x367cbc, skyMid: 0x6fa9d6, horizon: 0xcfe9f4, ground: 0x547f4c, groundDark: 0x3f6239, lit: false,
    hillFar: 0x7a9aa0, hillNear: 0x5f8580, townWall: 0xc2b4a0, townWallAlt: 0xb0a592,
    townRoof: 0x9a5d4d, townRoofAlt: 0x7b8790, towerWall: 0xd6c6a8, towerRoof: 0x7d5a4d,
    quay: 0xb4a58d, quayDark: 0x8a7f6d, quayLine: 0xd0c2aa,
    water: 0x4e86aa, waterDeep: 0x2a5d7d, waterLight: 0xd9f0f7,
    window: 0x9fc4d6, windowDim: 0x6f93a8,
  },
  dusk: {
    top: 0x2c2b58, skyMid: 0x75507a, horizon: 0xf3a568, ground: 0x3d5538, groundDark: 0x2c3f2a, lit: true,
    hillFar: 0x49405d, hillNear: 0x35304c, townWall: 0x4c4161, townWallAlt: 0x584b6c,
    townRoof: 0x2b2540, townRoofAlt: 0x5a3a45, towerWall: 0x6e5a78, towerRoof: 0x302845,
    quay: 0x6c5e70, quayDark: 0x463b52, quayLine: 0x8a798c,
    water: 0x2e2e5c, waterDeep: 0x17183c, waterLight: 0xf3aa70,
    window: 0xffd68a, windowDim: 0x4a3f55,
  },
};

/** Stable pseudo-random number for the painted background (no frame-to-frame flicker). */
function backdropHash(seed: number): number {
  const x = Math.sin(seed * 12.9898 + 78.233) * 43758.5453;
  return x - Math.floor(x);
}

const LANGUAGES: Record<string, { body: number; roof: number; door: number; style: 'gable' | 'dome' | 'flat' | 'wide' }> = {
  typescript: { body: 0x3f6f9e, roof: 0x2c4f73, door: 0x1d3550, style: 'wide' },
  javascript: { body: 0xb99a3c, roof: 0x8a7124, door: 0x5c4a17, style: 'gable' },
  python: { body: 0x477d59, roof: 0x2f5a3e, door: 0x22402c, style: 'dome' },
  go: { body: 0x3e879d, roof: 0x2b6274, door: 0x1d4453, style: 'flat' },
  rust: { body: 0xa8673f, roof: 0x7a4729, door: 0x53301c, style: 'gable' },
  java: { body: 0x8d4f3c, roof: 0x663726, door: 0x452418, style: 'flat' },
  csharp: { body: 0x5d5f97, roof: 0x434573, door: 0x2e304f, style: 'dome' },
  cpp: { body: 0x4a6f8f, roof: 0x35526b, door: 0x22384a, style: 'gable' },
  c: { body: 0x5a6a7a, roof: 0x414e5a, door: 0x2b343d, style: 'flat' },
  ruby: { body: 0x8e3f45, roof: 0x662b31, door: 0x451d22, style: 'gable' },
  php: { body: 0x5b5a86, roof: 0x424066, door: 0x2c2b47, style: 'dome' },
  swift: { body: 0xb0622e, roof: 0x84441d, door: 0x5a2e13, style: 'flat' },
  kotlin: { body: 0x6d4b8c, roof: 0x4f3368, door: 0x362349, style: 'gable' },
  shell: { body: 0x5a6b52, roof: 0x414e3b, door: 0x2b3527, style: 'flat' },
  html: { body: 0x9a5a38, roof: 0x723f24, door: 0x4e2a17, style: 'wide' },
  css: { body: 0x3e6e8e, roof: 0x2b5069, door: 0x1c374a, style: 'wide' },
  vue: { body: 0x3f7a66, roof: 0x2c594a, door: 0x1d3e32, style: 'gable' },
  svelte: { body: 0xa2523c, roof: 0x783a29, door: 0x52261a, style: 'gable' },
  dart: { body: 0x2f6f7d, roof: 0x204f5a, door: 0x15363e, style: 'flat' },
  lua: { body: 0x4a4f86, roof: 0x353963, door: 0x232646, style: 'dome' },
  elixir: { body: 0x6d4f74, roof: 0x4f3955, door: 0x36263b, style: 'gable' },
  haskell: { body: 0x5c4b7c, roof: 0x42355c, door: 0x2d243f, style: 'dome' },
  scala: { body: 0x93483c, roof: 0x6d3229, door: 0x4b221c, style: 'flat' },
  zig: { body: 0xa08435, roof: 0x786325, door: 0x544517, style: 'gable' },
  notebook: { body: 0x8b6c3a, roof: 0x665026, door: 0x463619, style: 'wide' },
  makefile: { body: 0x60706a, roof: 0x46534e, door: 0x2f3935, style: 'flat' },
  dockerfile: { body: 0x3a6f8a, roof: 0x285167, door: 0x1a3546, style: 'flat' },
  other: { body: 0x77705f, roof: 0x585245, door: 0x3d392f, style: 'gable' },
};

const SKY_BANDS = 12;

/** Short labels drawn under the specialization landmark. */
const SPECIALIZATION_LABELS: Record<string, string> = {
  industry: "工房街",
  academy: "学びの塔",
  commerce: "市",
  ai: "未来塔",
};

function lerpColor(a: number, b: number, t: number): number {
  const ar = (a >> 16) & 0xff;
  const ag = (a >> 8) & 0xff;
  const ab = a & 0xff;
  const br = (b >> 16) & 0xff;
  const bg = (b >> 8) & 0xff;
  const bb = b & 0xff;
  const r = Math.round(ar + (br - ar) * t);
  const g = Math.round(ag + (bg - ag) * t);
  const bl = Math.round(ab + (bb - ab) * t);
  return (r << 16) | (g << 8) | bl;
}

export class VillageRenderer {
  private app: Application | null = null;
  private stageRoot = new Container();
  private groundLayer = new Container();
  private decoLayer = new Container();
  private buildingLayer = new Container();
  private villagerLayer = new Container();
  /** Speech bubbles sit above the villagers but below the effects. */
  private bubbleLayer = new Container();
  private rareLayer = new Container();
  /** Occasional visitors (merchant, chest, traveller, festival) sit here. */
  private eventLayer = new Container();
  private eventSprite: Container | null = null;
  private eventBaseY = 0;
  private eventSignature = '';
  private rareSprites = new Map<string, RareSprite>();
  private overlay = new Graphics();
  private sky = new Graphics();
  private fxLayer = new Container();
  private fogLayer = new Container();
  private fogNodes: { node: Container; phase: number }[] = [];
  private puffs: { node: Graphics; vx: number; vy: number; life: number }[] = [];
  private plotXs: number[] = [];
  private knownBuildings = 0;
  private knownOpen = 0;
  private knownPurchased = 0;
  private sparks: Spark[] = [];
  /** Last observed token totals, so a burst only fires for new usage. */
  private tokenTotals = new Map<number, number>();
  private tokenSeeded = false;
  private tint: SeasonalTint = seasonalTint(seasonOf(new Date().getMonth() + 1));
  private phase: DayPhase = dayPhase(new Date().getHours());
  private season: Season = seasonOf(new Date().getMonth() + 1);
  private weather: SceneryWeather = 'clear';
  private snowTimer = 0;
  private rainTimer = 0;
  private actors: Actor[] = [];
  private sceneWidth = 0;
  private sceneHeight = 0;
  private state: VillageState | null = null;
  private houses: HouseEntry[] = [];
  private villagers: Villager[] = [];
  private agents: AgentSprite[] = [];
  private agentsSignature = '';
  private bubbles: Bubble[] = [];
  private pendingReply: { agentId: number; text: string; delay: number } | null = null;
  private chatterEnabled = true;
  private nextChatterAt = 3.5;
  private recentChatter = new Set<string>();
  private lastTalkAt = new Map<number, number>();
  private talkUntil = new Map<number, number>();
  private lastLevels = new Map<number, number>();
  private sceneSignature = '';
  private landscape: LandscapePlan = landscapePlan({
    commitsSeen: 0,
    buildingCount: 0,
    shopCount: 0,
  });
  /** Live agent rows keyed by id, refreshed only when a new state arrives. */
  private liveAgents = new Map<number, Agent>();
  private scrollX = 0;
  private maxScroll = 0;
  private dragging = false;
  private dragStartX = 0;
  private dragStartScroll = 0;
  private dragMoved = false;
  private suppressClick = false;
  private contentWidth = 0;
  private decoNodes: { id: string; node: Graphics }[] = [];
  private drag: {
    kind: 'building' | 'decoration';
    refId: string;
    node: Container;
    startClientX: number;
    startNodeX: number;
    moved: boolean;
  } | null = null;
  private animations = true;
  private lowPower = false;
  private clickThrough = false;
  private appreciation = true;
  private suspended = false;
  private elapsed = 0;
  private hovered: Building | null = null;
  private seasonalSprite: Container | null = null;
  private resizeObserver: ResizeObserver | null = null;
  private visibilityHandler = () => this.applyTickerState();
  private lifeLayer = new Container();
  /** Building lights mirrored in the water; scrolls with the foreground. */
  private reflectionLayer = new Container();
  /** Fixed water surface life (shimmer, boat, reeds) drawn in front of the quay. */
  private waterFx = new Container();
  private waterMotes: {
    node: Graphics;
    baseX: number;
    baseY: number;
    phase: number;
    speed: number;
    amp: number;
  }[] = [];
  private boat: Container | null = null;
  private boatBaseY = 0;
  private ambient: AmbientCreature[] = [];
  private ambientTimers: { kind: AmbientKind; timer: number }[] = [];
  private ambientKey = '';
  private pet: VillagePet | null = null;
  private petBubble: PetBubble | null = null;
  private greetingAt = new Map<number, number>();

  constructor(
    private readonly container: HTMLElement,
    private readonly canvas: HTMLCanvasElement,
    private readonly callbacks: VillageCallbacks,
  ) {}

  async init(): Promise<void> {
    const app = new Application();
    await app.init({
      canvas: this.canvas,
      resizeTo: this.container,
      backgroundAlpha: 0,
      antialias: true,
      preserveDrawingBuffer: true,
      resolution: Math.min(window.devicePixelRatio || 1, 2),
      autoDensity: true,
      powerPreference: 'low-power',
      preference: 'webgl',
    });
    this.app = app;
    app.stage.addChild(this.sky, this.stageRoot, this.waterFx, this.lifeLayer);
    this.stageRoot.addChild(
      this.reflectionLayer,
      this.groundLayer,
      this.decoLayer,
      this.fogLayer,
      this.buildingLayer,
      this.villagerLayer,
      this.bubbleLayer,
      this.rareLayer,
      this.eventLayer,
      this.fxLayer,
      this.overlay,
    );
    app.ticker.add((ticker) => {
      this.countFrame(ticker.deltaMS);
      this.tick(ticker.deltaMS);
    });
    app.ticker.maxFPS = 30;

    this.attachInput();
    this.createPet();
    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(this.container);
    document.addEventListener('visibilitychange', this.visibilityHandler);
    this.resize();
  }

  private frames = 0;
  private fpsClock = 0;
  private fps = 0;

  /** Rolling frames-per-second over roughly one second. */
  getFps(): number {
    return this.fps;
  }

  private countFrame(deltaMs: number): void {
    this.frames += 1;
    this.fpsClock += deltaMs;
    if (this.fpsClock >= 1000) {
      this.fps = (this.frames * 1000) / this.fpsClock;
      this.frames = 0;
      this.fpsClock = 0;
    }
  }

  /** Snapshot uses the on-screen canvas so the image keeps the exact framing. */
  snapshotCanvas(): HTMLCanvasElement | null {
    if (!this.app) return null;
    this.app.render();
    return this.app.canvas as HTMLCanvasElement;
  }

  destroy(): void {
    document.removeEventListener('visibilitychange', this.visibilityHandler);
    this.resizeObserver?.disconnect();
    this.app?.destroy(true, { children: true });
    this.app = null;
  }

  update(state: VillageState): void {
    const scenery = resolveScenery(state.settings);
    if (
      scenery.phase !== this.phase ||
      scenery.season !== this.season ||
      scenery.weather !== this.weather
    ) {
      this.phase = scenery.phase;
      this.season = scenery.season;
      this.weather = scenery.weather;
      this.tint = seasonalTint(scenery.season);
    }
    const levelled: number[] = [];
    for (const agent of state.agents) {
      const before = this.lastLevels.get(agent.id);
      if (before !== undefined && agent.level > before) levelled.push(agent.id);
    }
    this.lastLevels = new Map(state.agents.map((agent) => [agent.id, agent.level]));
    this.liveAgents = new Map(state.agents.map((agent) => [agent.id, agent]));
    this.state = state;
    this.animations = state.settings.animations;
    this.lowPower = state.settings.lowPower;
    this.clickThrough = state.settings.clickThrough;
    this.appreciation = state.settings.appreciation;
    this.chatterEnabled = state.settings.chatter !== false;
    if (!this.chatterEnabled || !this.animations) {
      this.clearBubbles();
      this.clearPetBubble();
    }
    if (!this.animations || this.lowPower) this.clearAmbient();
    // Polls that carry no visual change (wallet ticks, timestamps) skip the
    // full layer rebuild; the ticker state still follows settings/visibility.
    const signature = sceneSignature(state, scenery);
    if (signature !== this.sceneSignature) {
      this.sceneSignature = signature;
      this.rebuild();
    }
    this.applyTickerState();
    this.emitTokenBursts(state);
    if (this.chatterEnabled && this.animations) {
      for (const id of levelled) {
        const sprite = this.agents.find((entry) => entry.id === id);
        const live = state.agents.find((entry) => entry.id === id);
        if (sprite && live) this.showBubble(sprite, celebrationLine(live.job), 4.2);
      }
    }
  }

  /** Sparkles above an agent when its adapter reports new token usage. */
  private emitTokenBursts(state: VillageState): void {
    if (!this.app || !this.animations || this.lowPower) return;
    if (!state.settings.tokenEffects) return;
    if (!this.tokenSeeded) {
      for (const stat of state.agentStats) {
        this.tokenTotals.set(stat.agentId, stat.tokensToday);
      }
      this.tokenSeeded = true;
      return;
    }
    if (this.sparks.length >= 80) return;
    for (const stat of state.agentStats) {
      const previous = this.tokenTotals.get(stat.agentId) ?? 0;
      this.tokenTotals.set(stat.agentId, stat.tokensToday);
      const delta = stat.tokensToday - previous;
      if (delta <= 0) continue;
      const agent = this.agents.find((entry) => entry.id === stat.agentId);
      if (!agent) continue;
      const count = Math.min(10, 2 + Math.floor(Math.log10(delta + 1)));
      for (let i = 0; i < count; i += 1) {
        const node = new Graphics()
          .circle(0, 0, 1.4 + Math.random())
          .fill(i % 2 === 0 ? 0xffd66b : 0xfff3c4);
        node.x = agent.node.x + (Math.random() - 0.5) * 16;
        node.y = agent.node.y - 18 + (Math.random() - 0.5) * 6;
        this.fxLayer.addChild(node);
        this.sparks.push({
          node,
          vx: (Math.random() - 0.5) * 16,
          vy: -26 - Math.random() * 26,
          life: 0,
          maxLife: 0.8 + Math.random() * 0.5,
          spin: 0,
        });
      }
    }
  }

  /** Sparkles above one house: used for level-ups and reward payouts. */
  celebrate(repositoryId: number, gold = false): void {
    if (!this.app || !this.animations) return;
    const house = this.houses.find((entry) => entry.building.repositoryId === repositoryId);
    if (!house) return;
    const palette = gold
      ? [0xffd66b, 0xfff3c4, 0xf5a623, 0xffffff]
      : [0xbff0d9, 0xffffff, 0xffd3e0];
    const restY = house.node.y;
    const restScale = house.node.scale.x;
    this.actors.push({
      node: house.node,
      age: 0,
      duration: 0.55,
      persist: true,
      update: (age) => {
        const progress = Math.min(1, age / 0.55);
        const lift = Math.sin(progress * Math.PI);
        house.node.y = restY - lift * 7;
        house.node.scale.set(restScale * (1 + lift * 0.05));
        if (progress >= 1) {
          house.node.y = restY;
          house.node.scale.set(restScale);
        }
      },
    });
    for (let i = 0; i < 22; i += 1) {
      const radius = 2.2 + Math.random() * 2.4;
      const node = new Graphics().circle(0, 0, radius).fill(palette[i % palette.length]);
      node.x = house.x + (Math.random() - 0.5) * house.width * 0.7;
      node.y = house.node.y - 76 + (Math.random() - 0.5) * 26;
      const angle = -Math.PI / 2 + (Math.random() - 0.5) * 1.9;
      const speed = 60 + Math.random() * 150;
      this.fxLayer.addChild(node);
      this.sparks.push({
        node,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed,
        life: 0,
        maxLife: 0.7 + Math.random() * 0.5,
        spin: (Math.random() - 0.5) * 5,
      });
    }
  }

  /** A small puff when a working agent finishes its turn. */
  private spawnAgentBurst(agent: AgentSprite): void {
    if (this.sparks.length >= 120) return;
    for (let i = 0; i < 6; i += 1) {
      const node = new Graphics().circle(0, 0, 1.6).fill(i % 2 === 0 ? 0xffd66b : 0xffffff);
      node.x = agent.node.x + (Math.random() - 0.5) * 14;
      node.y = agent.node.y - 16 + (Math.random() - 0.5) * 8;
      this.fxLayer.addChild(node);
      this.sparks.push({
        node,
        vx: (Math.random() - 0.5) * 30,
        vy: -30 - Math.random() * 30,
        life: 0,
        maxLife: 0.6 + Math.random() * 0.3,
        spin: 0,
      });
    }
  }

  /** A tiny sparkle above a working villager. */
  private spawnAgentSpark(agent: AgentSprite): void {
    const node = new Graphics().circle(0, 0, 1.5).fill(0xfff0b8, 0.95);
    node.x = agent.node.x + (Math.random() - 0.5) * 10;
    node.y = agent.node.y - 16;
    this.fxLayer.addChild(node);
    this.sparks.push({
      node,
      vx: (Math.random() - 0.5) * 12,
      vy: -18 - Math.random() * 10,
      gravity: -8,
      life: 0,
      maxLife: 0.8,
      spin: 0,
    });
  }

  /** "z" drifting up from a resting villager. */
  private spawnRestMark(agent: AgentSprite): void {
    const node = new Text({
      text: "z",
      style: {
        fontFamily: "Segoe UI, sans-serif",
        fontSize: 12,
        fill: 0xdfe6ee,
        stroke: { color: 0x14170f, width: 3 },
      },
    });
    node.anchor.set(0.5, 1);
    node.x = agent.node.x + 6;
    node.y = agent.node.y - 18;
    this.addActor(node, 1.8, (age) => {
      node.y -= age * 10;
      node.alpha = Math.max(0, 1 - age / 1.8);
      node.scale.set(1 + age * 0.15);
    });
  }

  private hasBubble(agentId: number): boolean {
    return this.bubbles.some((bubble) => bubble.agentId === agentId);
  }

  private clearBubbles(): void {
    for (const bubble of this.bubbles) bubble.node.destroy({ children: true });
    this.bubbles = [];
    this.pendingReply = null;
  }

  private say(agent: AgentSprite, text: string, duration = bubbleDuration(text)): void {
    this.showBubble(agent, text, duration);
    this.lastTalkAt.set(agent.id, this.elapsed);
    this.talkUntil.set(agent.id, this.elapsed + 0.7);
  }

  /** A rounded bubble with a small tail, popped in above one villager. */
  private showBubble(agent: AgentSprite, text: string, duration = bubbleDuration(text)): void {
    if (!this.app || !text) return;
    const existing = this.bubbles.find((bubble) => bubble.agentId === agent.id);
    if (existing) {
      existing.node.destroy({ children: true });
      this.bubbles = this.bubbles.filter((bubble) => bubble !== existing);
    }
    while (this.bubbles.length >= maxChatterBubbles(this.lowPower)) {
      const oldest = this.bubbles.shift();
      oldest?.node.destroy({ children: true });
    }
    const label = new Text({
      text,
      style: {
        fontFamily: "Segoe UI, Yu Gothic UI, sans-serif",
        fontSize: 11,
        fill: 0xfff4d8,
        align: "center",
        lineHeight: 14,
        wordWrap: true,
        wordWrapWidth: 150,
        breakWords: true,
      },
    });
    label.anchor.set(0.5, 0.5);
    const width = Math.ceil(label.width) + 14;
    const height = Math.ceil(label.height) + 10;
    label.y = -height / 2;
    const background = new Graphics();
    background
      .roundRect(-width / 2, -height, width, height, 6)
      .fill({ color: 0x1b1d16, alpha: 0.95 })
      .stroke({ color: 0xf0e3bf, width: 1.1, alpha: 0.72 });
    background.poly([-4, -1, 0, 5.5, 4, -1]).fill(0x1b1d16);
    const node = new Container();
    node.addChild(background, label);
    const half = width / 2 + 6;
    const clamped = Math.min(Math.max(agent.node.x, half), Math.max(half, this.contentWidth - half));
    node.x = clamped;
    node.y = agent.node.y - agent.bubbleLift;
    node.alpha = 0;
    node.scale.set(0.72);
    this.bubbleLayer.addChild(node);
    this.bubbles.push({ node, agentId: agent.id, age: 0, duration, offsetX: clamped - agent.node.x });
  }

  private tickChatter(dt: number): void {
    for (let index = this.bubbles.length - 1; index >= 0; index -= 1) {
      const bubble = this.bubbles[index];
      bubble.age += dt;
      const agent = this.agents.find((entry) => entry.id === bubble.agentId);
      if (agent) {
        bubble.node.x = agent.node.x + bubble.offsetX;
        bubble.node.y = agent.node.y - agent.bubbleLift - Math.min(1.6, bubble.age * 0.9);
      }
      const pop = Math.min(1, bubble.age / 0.18);
      const c1 = 1.70158;
      const c3 = c1 + 1;
      const eased = 1 + c3 * Math.pow(pop - 1, 3) + c1 * Math.pow(pop - 1, 2);
      bubble.node.scale.set(0.72 + 0.28 * eased);
      const fadeIn = Math.min(1, bubble.age / 0.12);
      const fadeOut = Math.max(0, (bubble.age - (bubble.duration - 0.4)) / 0.4);
      bubble.node.alpha = fadeIn * (1 - Math.min(1, fadeOut));
      if (bubble.age >= bubble.duration || !agent) {
        bubble.node.destroy({ children: true });
        this.bubbles.splice(index, 1);
      }
    }

    if (this.pendingReply) {
      this.pendingReply.delay -= dt;
      if (this.pendingReply.delay <= 0) {
        const { agentId, text } = this.pendingReply;
        this.pendingReply = null;
        const agent = this.agents.find((entry) => entry.id === agentId);
        if (agent) {
          this.say(agent, text);
          this.spawnTalkMark(agent);
        }
      }
    }

    if (!this.chatterEnabled || !this.animations || this.agents.length === 0) return;
    if (this.pendingReply || this.elapsed < this.nextChatterAt) return;
    if (this.bubbles.length >= maxChatterBubbles(this.lowPower)) return;
    this.nextChatterAt = this.elapsed + chatterDelay(this.agents.length, this.lowPower);
    this.startChatter();
  }

  private startChatter(): void {
    const now = this.elapsed;
    const available = this.agents.filter(
      (agent) => !this.hasBubble(agent.id) && now - (this.lastTalkAt.get(agent.id) ?? -999) > 6,
    );
    if (available.length === 0) return;
    const pair = this.pickPair(available);
    if (pair && Math.random() < 0.55) {
      const scene = this.chatterScene();
      const lines = pairExchange(
        pair.tier,
        this.chatterAgent(pair.a),
        this.chatterAgent(pair.b),
        scene,
        this.recentChatter,
      );
      this.say(pair.a, lines.a);
      this.pendingReply = { agentId: pair.b.id, text: lines.b, delay: 1.15 + Math.random() * 0.55 };
      this.lastTalkAt.set(pair.b.id, now);
      this.spawnTalkLink(pair.a, pair.b, pair.tier);
      return;
    }
    const agent = available[Math.floor(Math.random() * available.length)];
    if (!agent) return;
    const scene = this.chatterScene();
    const line =
      scene.eventKind && Math.random() < 0.3
        ? eventLine(scene.eventKind, this.recentChatter)
        : soloLine(this.chatterAgent(agent), scene, this.recentChatter);
    this.say(agent, line || soloLine(this.chatterAgent(agent), scene, this.recentChatter));
  }

  /** A related pair, or two villagers standing close enough to chat. */
  private pickPair(available: AgentSprite[]): { a: AgentSprite; b: AgentSprite; tier: string } | null {
    const active = new Set(available.map((agent) => agent.id));
    const byId = new Map(this.agents.map((agent) => [agent.id, agent]));
    const candidates: { a: AgentSprite; b: AgentSprite; tier: string }[] = [];
    const seen = new Set<string>();
    for (const relation of this.state?.relations ?? []) {
      if (!active.has(relation.aId) || !active.has(relation.bId)) continue;
      const a = byId.get(relation.aId);
      const b = byId.get(relation.bId);
      if (!a || !b || a.resting || b.resting) continue;
      if (Math.abs(a.node.x - b.node.x) > 260) continue;
      const key = `${Math.min(a.id, b.id)}:${Math.max(a.id, b.id)}`;
      if (seen.has(key)) continue;
      seen.add(key);
      candidates.push({ a, b, tier: relation.tier });
    }
    for (let i = 0; i < available.length; i += 1) {
      for (let j = i + 1; j < available.length; j += 1) {
        const a = available[i];
        const b = available[j];
        if (!a || !b || a.resting || b.resting) continue;
        if (Math.abs(a.node.x - b.node.x) > 170) continue;
        const key = `${Math.min(a.id, b.id)}:${Math.max(a.id, b.id)}`;
        if (seen.has(key)) continue;
        seen.add(key);
        candidates.push({ a, b, tier: "neighbor" });
      }
    }
    if (candidates.length === 0) return null;
    return candidates[Math.floor(Math.random() * candidates.length)] ?? null;
  }

  private chatterAgent(sprite: AgentSprite): ChatterAgent {
    const live = this.state?.agents.find((agent) => agent.id === sprite.id);
    const stat = this.state?.agentStats.find((entry) => entry.agentId === sprite.id);
    return {
      name: live?.name ?? "村人",
      job: live?.job ?? "artisan",
      level: sprite.level,
      mood: sprite.mood,
      tokensToday: stat?.tokensToday ?? 0,
    };
  }

  private chatterScene(): ChatterScene {
    return {
      season: this.season,
      weather: this.weather,
      phase: this.phase,
      specialization: this.state?.specialization ?? "none",
      eventKind: this.state?.randomEvents[0]?.kind ?? null,
    };
  }

  /** Three dots travelling from the speaker to the listener. */
  private spawnTalkLink(a: AgentSprite, b: AgentSprite, tier: string): void {
    const color = tier === "close" ? 0xffb6c9 : tier === "friends" ? 0xa9e6c9 : 0xc9ddff;
    for (let i = 0; i < 3; i += 1) {
      const node = new Graphics().circle(0, 0, 1.3).fill(color);
      const delay = i * 0.1;
      const duration = 0.62 + delay;
      this.addActor(node, duration, (age) => {
        const t = Math.max(0, Math.min(1, (age - delay) / 0.62));
        node.x = a.node.x + (b.node.x - a.node.x) * t;
        node.y = a.node.y - 18 + (b.node.y - a.node.y) * t - Math.sin(Math.PI * t) * 7;
        node.alpha = Math.sin(Math.PI * t) * 0.9;
      });
    }
  }

  private spawnTalkMark(agent: AgentSprite): void {
    const ring = new Graphics()
      .circle(0, 0, 6)
      .stroke({ color: 0xfff0c8, width: 1.1, alpha: 0.85 });
    ring.x = agent.node.x;
    ring.y = agent.node.y - 13;
    this.addActor(ring, 0.5, (age) => {
      ring.scale.set(1 + (age / 0.5) * 1.6);
      ring.alpha = 0.85 * (1 - age / 0.5);
    });
  }

  /**
   * Plays one short animation for a freshly synced batch of activity.
   * `count` is how many events the animation stands for; large batches add a
   * "×N" badge and a slightly bigger celebration instead of more effects.
   */
  playActivity(event: ActivityEvent, count = 1): void {
    if (!this.app || !this.animations) return;
    const house = this.houses.find((entry) => entry.building.repositoryId === event.repositoryId);
    if (!house) return;
    if (this.actors.length >= 3) return;
    switch (event.kind) {
      case 'commit':
        this.showWorker(house);
        if (count >= 5) this.celebrate(event.repositoryId, false);
        break;
      case 'pr_merge':
        this.showRibbon(house);
        this.celebrate(event.repositoryId, true);
        if (count >= 3) this.spawnBurst(house, [0xfff3c4, 0xffd66b, 0xff8fb1], 12);
        break;
      case 'issue_closed':
        this.showCheck(house);
        break;
      case 'release':
        this.showRelease(house);
        if (count >= 2) this.spawnBurst(house, [0xffffff, 0xffd66b, 0x9fd8ff], 12);
        break;
      default:
        break;
    }
    if (count > 1) this.showBatchBadge(house, event.kind, count);
  }

  /** Floating "×N" pill that explains a summarised burst of activity. */
  private showBatchBadge(house: HouseEntry, kind: ActivityEvent['kind'], count: number): void {
    const colors: Record<string, number> = {
      commit: 0x9fd8ff,
      pr_merge: 0xf5c451,
      issue_closed: 0x9ff0bf,
      release: 0xffb6c9,
    };
    const labels: Record<string, string> = {
      commit: 'コミット',
      pr_merge: 'マージ',
      issue_closed: 'クローズ',
      release: 'リリース',
    };
    const badge = new Container();
    const label = labels[kind] ?? kind;
    const text = new Text({
      text: `${label} ×${count}`,
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: 11,
        fontWeight: '600',
        fill: 0x16253d,
      },
    });
    const w = text.width + 12;
    const h = 18;
    const bg = new Graphics()
      .roundRect(-w / 2, -h / 2, w, h, 9)
      .fill(colors[kind] ?? 0xd9e8ff, 0.94)
      .stroke({ color: 0xffffff, width: 1, alpha: 0.7 });
    text.anchor.set(0.5);
    badge.addChild(bg, text);
    badge.x = house.x;
    const baseY = house.node.y - house.width * 0.55 - 30;
    badge.y = baseY;
    badge.alpha = 0;
    this.addActor(badge, 2.2, (age) => {
      badge.alpha = age < 0.2 ? age / 0.2 : age > 1.7 ? Math.max(0, 1 - (age - 1.7) / 0.5) : 1;
      badge.y = baseY - Math.min(16, age * 8);
    });
  }

  private addActor(node: Container, duration: number, update: Actor['update']): void {
    this.playOn(this.fxLayer, node, duration, update);
  }

  /** Runs one short animation on an arbitrary layer (hearts above the cat, for instance). */
  private playOn(layer: Container, node: Container, duration: number, update: Actor['update']): void {
    layer.addChild(node);
    this.actors.push({ node, age: 0, duration, update });
  }

  /** A friendly line and hearts when the user clicks a villager. */
  private greetAgent(agentId: number): void {
    if (!this.animations) return;
    const sprite = this.agents.find((agent) => agent.id === agentId);
    const live = this.state?.agents.find((agent) => agent.id === agentId);
    if (!sprite || !live) return;
    const last = this.greetingAt.get(agentId) ?? -999;
    if (this.elapsed - last < 0.6) return;
    this.greetingAt.set(agentId, this.elapsed);
    this.spawnHearts(sprite.node.x, sprite.node.y - 20, this.fxLayer);
    if (this.chatterEnabled) this.say(sprite, greetingLine(live.job, this.phase));
  }

  /** Three small hearts drifting up from a character. */
  private spawnHearts(x: number, y: number, layer: Container): void {
    if (!this.animations) return;
    for (let index = 0; index < 3; index += 1) {
      const heart = new Graphics()
        .circle(-2.2, -1.4, 2.4)
        .fill(0xffb6c9)
        .circle(2.2, -1.4, 2.4)
        .fill(0xffb6c9)
        .poly([-4.4, 0, 4.4, 0, 0, 5.6])
        .fill(0xffb6c9);
      const ox = x + (Math.random() - 0.5) * 14;
      const oy = y + (Math.random() - 0.5) * 4;
      const phase = Math.random() * Math.PI * 2;
      const rise = 16 + Math.random() * 10;
      heart.x = ox;
      heart.y = oy;
      heart.alpha = 0;
      heart.scale.set(0.85);
      this.playOn(layer, heart, 1.05 + index * 0.08, (age) => {
        const progress = Math.min(1, age / 1.05);
        heart.x = ox + Math.sin(age * 3 + phase) * 4;
        heart.y = oy - progress * rise;
        heart.alpha = Math.min(1, age / 0.12) * (1 - progress * progress);
        heart.scale.set(0.85 + Math.min(0.3, progress * 0.5));
      });
    }
  }

  /** The village cat: a small companion that wanders, naps at night and likes clicks. */
  private createPet(): void {
    if (this.pet) return;
    const node = new Container();
    const shadow = new Graphics()
      .ellipse(0, 2, 13, 3.2)
      .fill({ color: 0x000000, alpha: 0.2 });
    const art = new Container();
    const body = new Graphics();
    body.roundRect(-10, -13, 19, 10, 5).fill(0xd9924f);
    body.roundRect(-5, -7, 11, 4, 2).fill(0xf3ddb8);
    body.circle(9, -16, 5.4).fill(0xd9924f);
    body.poly([4.5, -20, 6.5, -25, 9, -20]).fill(0xd9924f);
    body.poly([10, -20, 12.5, -25, 13.5, -19]).fill(0xd9924f);
    body.poly([5.8, -20.5, 6.8, -23, 7.8, -20.5]).fill(0xf0b6a2);
    body.poly([10.8, -20.5, 11.8, -23, 12.6, -19.8]).fill(0xf0b6a2);
    body.circle(7.4, -16.4, 0.9).fill(0x2b2118);
    body.circle(11, -16.4, 0.9).fill(0x2b2118);
    body.poly([8.6, -14.4, 10, -14.4, 9.3, -13.5]).fill(0xf09a8a);
    body.roundRect(-8, -6, 3.2, 6, 1.5).fill(0xc47f43);
    body.roundRect(4, -6, 3.2, 6, 1.5).fill(0xc47f43);
    const tail = new Graphics();
    tail.moveTo(0, 0).quadraticCurveTo(-8, -6, -2, -12).stroke({ width: 2.6, color: 0xd9924f });
    tail.x = -9;
    tail.y = -10;
    art.addChild(body, tail);
    node.addChild(shadow, art);
    node.eventMode = 'static';
    node.cursor = 'pointer';
    node.hitArea = new Rectangle(-16, -28, 36, 36);
    node.on('pointertap', () => {
      if (this.suppressClick) return;
      this.greetPet();
    });
    this.lifeLayer.addChild(node);
    this.pet = {
      node,
      art,
      tail,
      x: 0,
      targetX: 0,
      dir: 1,
      walking: false,
      pause: 1.4 + Math.random() * 2,
      hop: 0,
    };
    this.placePet();
  }

  private petGroundY(): number {
    return Math.round(this.sceneHeight * 0.62) + 44;
  }

  private placePet(): void {
    const pet = this.pet;
    if (!pet || this.sceneWidth <= 0 || this.sceneHeight <= 0) return;
    const margin = 24;
    const maxX = Math.max(margin, this.sceneWidth - margin);
    if (pet.x <= 0) pet.x = Math.min(maxX, this.sceneWidth * 0.72);
    pet.x = Math.min(Math.max(pet.x, margin), maxX);
    if (pet.targetX <= 0) pet.targetX = pet.x;
    pet.targetX = Math.min(Math.max(pet.targetX, margin), maxX);
    pet.node.x = pet.x;
    pet.node.y = this.petGroundY();
  }

  private greetPet(): void {
    const pet = this.pet;
    if (!pet || !this.animations) return;
    pet.hop = 0.55;
    pet.walking = false;
    pet.pause = Math.max(pet.pause, 1.8);
    this.spawnHearts(pet.node.x, pet.node.y - 24, this.lifeLayer);
    if (this.chatterEnabled) this.showPetBubble(petLine());
  }

  private showPetBubble(text: string): void {
    const pet = this.pet;
    if (!pet || !text) return;
    this.clearPetBubble();
    const label = new Text({
      text,
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: 10,
        fill: 0xfff4d8,
        align: 'center',
        lineHeight: 13,
        wordWrap: true,
        wordWrapWidth: 150,
        breakWords: true,
      },
    });
    label.anchor.set(0.5, 0.5);
    const width = Math.ceil(label.width) + 14;
    const height = Math.ceil(label.height) + 10;
    label.y = -height / 2;
    const background = new Graphics()
      .roundRect(-width / 2, -height, width, height, 6)
      .fill({ color: 0x1b1d16, alpha: 0.95 })
      .stroke({ color: 0xf0e3bf, width: 1.1, alpha: 0.72 });
    background.poly([-4, -1, 0, 5.5, 4, -1]).fill(0x1b1d16);
    const node = new Container();
    node.addChild(background, label);
    const half = width / 2 + 6;
    const x = Math.min(Math.max(pet.node.x, half), Math.max(half, this.sceneWidth - half));
    node.x = x;
    node.y = pet.node.y - 30;
    node.alpha = 0;
    node.scale.set(0.72);
    this.lifeLayer.addChild(node);
    this.petBubble = { node, age: 0, duration: bubbleDuration(text), offsetX: x - pet.node.x };
  }

  private clearPetBubble(): void {
    this.petBubble?.node.destroy({ children: true });
    this.petBubble = null;
  }

  private tickPetBubble(dt: number): void {
    const bubble = this.petBubble;
    if (!bubble) return;
    bubble.age += dt;
    const pet = this.pet;
    if (pet) {
      bubble.node.x = pet.node.x + bubble.offsetX;
      bubble.node.y = pet.node.y - 30 - Math.min(1.6, bubble.age * 0.9);
    }
    const pop = Math.min(1, bubble.age / 0.18);
    const c1 = 1.70158;
    const c3 = c1 + 1;
    const eased = 1 + c3 * Math.pow(pop - 1, 3) + c1 * Math.pow(pop - 1, 2);
    bubble.node.scale.set(0.72 + 0.28 * eased);
    const fadeIn = Math.min(1, bubble.age / 0.12);
    const fadeOut = Math.max(0, (bubble.age - (bubble.duration - 0.4)) / 0.4);
    bubble.node.alpha = fadeIn * (1 - Math.min(1, fadeOut));
    if (bubble.age >= bubble.duration) this.clearPetBubble();
  }

  private tickPet(dt: number): void {
    const pet = this.pet;
    if (!pet) return;
    if (!this.lowPower) {
      if (pet.walking) {
        const delta = pet.targetX - pet.x;
        const step = 15 * dt;
        if (Math.abs(delta) <= step) {
          pet.x = pet.targetX;
          pet.walking = false;
          pet.pause = petPause(this.phase === 'night', false);
        } else {
          pet.x += Math.sign(delta) * step;
          pet.dir = Math.sign(delta) >= 0 ? 1 : -1;
        }
      } else {
        pet.pause -= dt;
        if (pet.pause <= 0) {
          const margin = 24;
          const maxX = Math.max(margin, this.sceneWidth - margin);
          let target = margin + Math.random() * Math.max(1, maxX - margin);
          if (Math.abs(target - pet.x) < 24) {
            target = pet.x + (Math.random() > 0.5 ? 60 : -60);
          }
          pet.targetX = Math.min(Math.max(target, margin), maxX);
          pet.walking = true;
        }
      }
    }
    const maxX = Math.max(24, this.sceneWidth - 24);
    pet.x = Math.min(Math.max(pet.x, 24), maxX);
    pet.node.x = pet.x;
    const sleeping = this.phase === 'night' && !pet.walking;
    const bob = pet.walking ? Math.abs(Math.sin(this.elapsed * 8)) * 1.4 : 0;
    if (pet.hop > 0) pet.hop = Math.max(0, pet.hop - dt);
    const hop = pet.hop > 0 ? Math.sin((pet.hop / 0.55) * Math.PI) * 8 : 0;
    pet.node.y = this.petGroundY() - hop - bob;
    pet.art.scale.x = pet.dir;
    pet.art.scale.y = sleeping ? 0.89 : 1;
    pet.tail.rotation = pet.walking
      ? Math.sin(this.elapsed * 9) * 0.25
      : Math.sin(this.elapsed * 2.2) * 0.45;
  }

  private tickLife(dt: number): void {
    if (!this.animations) return;
    this.tickPetBubble(dt);
    this.tickPet(dt);
    if (this.lowPower) return;
    const rules = ambientRules(this.phase, this.season, this.weather);
    const key = `${this.phase}|${this.season}|${this.weather}`;
    if (key !== this.ambientKey) {
      this.ambientKey = key;
      this.clearAmbient();
      this.ambientTimers = rules.map((rule) => ({
        kind: rule.kind,
        timer: rule.every * (0.35 + Math.random() * 0.6),
      }));
    }
    if (rules.length === 0) return;
    for (const timer of this.ambientTimers) {
      timer.timer -= dt;
      if (timer.timer > 0) continue;
      const rule = rules.find((entry) => entry.kind === timer.kind);
      if (!rule) {
        timer.timer = 4;
        continue;
      }
      const alive = this.ambient.filter((creature) => creature.kind === rule.kind).length;
      if (alive < rule.max && this.ambient.length < 18) this.spawnAmbient(rule);
      timer.timer = rule.every * (0.7 + Math.random() * 0.6);
    }
    this.tickAmbient(dt);
  }

  private clearAmbient(): void {
    for (const creature of this.ambient) creature.node.destroy({ children: true });
    this.ambient = [];
  }

  private spawnAmbient(rule: AmbientRule): void {
    const life = rule.minLife + Math.random() * (rule.maxLife - rule.minLife);
    const width = Math.max(1, this.sceneWidth);
    const horizon = this.sceneHeight * 0.62;
    if (rule.kind === 'shootingStar') {
      const node = new Graphics()
        .moveTo(0, 0)
        .lineTo(11, 5)
        .stroke({ width: 1.4, color: 0xfff4d0, alpha: 0.9 })
        .circle(11, 5, 1.2)
        .fill(0xfff4d0);
      const x = width * (0.15 + Math.random() * 0.65);
      const y = this.sceneHeight * (0.1 + Math.random() * 0.22);
      node.rotation = 0.32;
      node.position.set(x, y);
      node.alpha = 0;
      this.lifeLayer.addChild(node);
      this.ambient.push({
        kind: rule.kind,
        node,
        age: 0,
        life,
        originX: x,
        originY: y,
        phase: Math.random() * 6.28,
        dir: 1,
        speed: 90 + Math.random() * 50,
        drift: 0,
      });
      return;
    }
    if (rule.kind === 'bird') {
      const node = new Container();
      const count = 2 + Math.floor(Math.random() * 3);
      for (let index = 0; index < count; index += 1) {
        const bird = new Graphics()
          .poly([-4, 0, 0, -3, 4, 0])
          .stroke({ width: 1.2, color: 0x3a3d44 });
        bird.x = Math.abs(index - (count - 1) / 2) * 9;
        bird.y = Math.abs(index - (count - 1) / 2) * -3 + index * 2;
        node.addChild(bird);
      }
      const dir = Math.random() > 0.5 ? 1 : -1;
      const x = dir > 0 ? -30 : width + 30;
      const y = this.sceneHeight * (0.14 + Math.random() * 0.22);
      node.x = x;
      node.y = y;
      node.scale.x = dir;
      this.lifeLayer.addChild(node);
      this.ambient.push({
        kind: rule.kind,
        node,
        age: 0,
        life,
        originX: x,
        originY: y,
        phase: Math.random() * 6.28,
        dir,
        speed: (width + 60) / life,
        drift: 0,
      });
      return;
    }
    if (rule.kind === 'firefly') {
      const node = new Container();
      node.addChild(new Graphics().circle(0, 0, 5.5).fill({ color: 0xe8f59a, alpha: 0.16 }));
      node.addChild(new Graphics().circle(0, 0, 1.4).fill(0xfff8b0));
      const x = Math.random() * width;
      const y = horizon * 0.78 + Math.random() * (this.sceneHeight * 0.24);
      node.position.set(x, y);
      node.alpha = 0;
      this.lifeLayer.addChild(node);
      this.ambient.push({
        kind: rule.kind,
        node,
        age: 0,
        life,
        originX: x,
        originY: y,
        phase: Math.random() * 6.28,
        dir: 1,
        speed: 0,
        drift: 0,
      });
      return;
    }
    if (rule.kind === 'butterfly') {
      const colour = [0xffe08a, 0xf7b7d2, 0xb8d8ff][Math.floor(Math.random() * 3)] ?? 0xffe08a;
      const node = new Graphics();
      node.ellipse(-4.5, -1.5, 4.6, 3.6).fill(colour);
      node.ellipse(4.5, -1.5, 4.6, 3.6).fill(colour);
      node.ellipse(-3, 1.2, 3, 2.3).fill(colour, 0.85);
      node.ellipse(3, 1.2, 3, 2.3).fill(colour, 0.85);
      node.rect(-0.7, -4, 1.4, 8).fill(0x3a3228);
      const x = 24 + Math.random() * Math.max(1, width - 48);
      const y = horizon + 6 + Math.random() * 46;
      node.position.set(x, y);
      node.alpha = 0;
      this.lifeLayer.addChild(node);
      this.ambient.push({
        kind: rule.kind,
        node,
        age: 0,
        life,
        originX: x,
        originY: y,
        phase: Math.random() * 6.28,
        dir: 1,
        speed: 0,
        drift: 0,
      });
      return;
    }
    const isLeaf = rule.kind === 'leaf';
    const leafColour = [0xd9924f, 0xc9652f, 0xe3b04b][Math.floor(Math.random() * 3)] ?? 0xd9924f;
    const node = new Graphics()
      .ellipse(0, 0, isLeaf ? 3.2 : 2.6, isLeaf ? 1.7 : 1.4)
      .fill(isLeaf ? leafColour : 0xffc9dc);
    const x = 16 + Math.random() * Math.max(1, width - 32);
    const y = -8;
    node.position.set(x, y);
    node.alpha = 0;
    this.lifeLayer.addChild(node);
    this.ambient.push({
      kind: rule.kind,
      node,
      age: 0,
      life,
      originX: x,
      originY: y,
      phase: Math.random() * 6.28,
      dir: 1,
      speed: isLeaf ? 22 + Math.random() * 16 : 16 + Math.random() * 12,
      drift: (Math.random() - 0.5) * 18,
    });
  }

  private tickAmbient(dt: number): void {
    const ground = Math.round(this.sceneHeight * 0.62) + 48;
    for (let index = this.ambient.length - 1; index >= 0; index -= 1) {
      const creature = this.ambient[index];
      if (!creature) continue;
      creature.age += dt;
      const node = creature.node;
      const fadeIn = Math.min(1, creature.age / 0.35);
      const fadeOut = Math.min(1, Math.max(0, (creature.life - creature.age) / 0.45));
      node.alpha = fadeIn * fadeOut;
      switch (creature.kind) {
        case 'firefly':
          node.x = creature.originX + Math.sin(creature.age * 0.7 + creature.phase) * 16;
          node.y = creature.originY + Math.cos(creature.age * 0.5 + creature.phase) * 8;
          node.alpha = fadeIn * fadeOut * (0.35 + 0.65 * Math.abs(Math.sin(creature.age * 2.3 + creature.phase)));
          break;
        case 'butterfly':
          node.x = creature.originX + Math.sin(creature.age * 0.9 + creature.phase) * 22;
          node.y = creature.originY + Math.sin(creature.age * 2.3 + creature.phase) * 7;
          node.scale.x = 0.35 + 0.65 * Math.abs(Math.sin(creature.age * 10 + creature.phase));
          break;
        case 'bird':
          node.x = creature.originX + creature.dir * creature.speed * creature.age;
          node.y = creature.originY + Math.sin(creature.age * 2 + creature.phase) * 2;
          break;
        case 'shootingStar':
          node.x = creature.originX + creature.age * creature.speed * 0.8;
          node.y = creature.originY - creature.age * creature.speed * 0.35;
          break;
        default:
          node.x = creature.originX + Math.sin(creature.age * 1.6 + creature.phase) * 10 + creature.drift * creature.age;
          node.y = creature.originY + creature.speed * creature.age;
          node.rotation = creature.age * 2.5 + creature.phase;
          break;
      }
      const falls = creature.kind === 'petal' || creature.kind === 'leaf';
      const gone =
        creature.age >= creature.life ||
        node.x < -40 ||
        node.x > this.sceneWidth + 40 ||
        (falls && node.y > ground);
      if (gone) {
        node.destroy({ children: true });
        this.ambient.splice(index, 1);
      }
    }
  }

  private showWorker(house: HouseEntry): void {
    const node = new Container();
    const tool = new Graphics().rect(0, 0, 2.2, 9).fill(0x8a6a4a);
    tool.position.set(3.5, -9);
    const body = new Graphics().roundRect(-4.5, -10, 9, 12, 3).fill(0xc25a3a);
    const head = new Graphics().circle(0, -14, 4.2).fill(0xf2c9a0);
    const hat = new Graphics().rect(-5.6, -19.8, 11.2, 3.2).fill(0xffd166);
    const legs = new Graphics()
      .rect(-3, 2, 2.4, 5)
      .fill(0x1d3550)
      .rect(0.6, 2, 2.4, 5)
      .fill(0x1d3550);
    node.addChild(legs, body, head, hat, tool);
    node.scale.set(1.25);
    const baseY = house.node.y + 3;
    node.y = baseY;
    const startX = house.x - house.width * 0.5 - 34;
    const stopX = house.x - house.width * 0.22 - 6;
    node.x = startX;
    node.alpha = 0;
    let swingIndex = 0;
    this.addActor(node, 2.6, (age) => {
      const walk = Math.min(1, age / 0.9);
      node.x = startX + (stopX - startX) * walk;
      node.alpha = Math.min(1, age / 0.18);
      if (age < 0.9) {
        node.y = baseY + Math.sin(age * 18) * 0.8;
        return;
      }
      node.y = baseY;
      tool.rotation = age < 2.15 ? Math.sin((age - 0.9) * 14) * 0.8 : 0;
      const step = Math.floor((age - 0.9) / 0.4);
      if (step > swingIndex && age < 2.1) {
        swingIndex = step;
        this.spawnDust(stopX + 6, house.node.y - 8);
      }
      if (age > 2.2) node.alpha = Math.max(0, 1 - (age - 2.2) / 0.4);
    });
  }

  private showRibbon(house: HouseEntry): void {
    const node = new Container();
    const banner = new Graphics().rect(-14, -4, 28, 7).fill(0xf5c451);
    const left = new Graphics().rect(-16, -14, 2, 14).fill(0x8a6a4a);
    const right = new Graphics().rect(14, -14, 2, 14).fill(0x8a6a4a);
    node.addChild(left, right, banner);
    node.x = house.x;
    const baseY = house.node.y - house.width * 0.55 - 12;
    node.y = baseY;
    this.addActor(node, 1.4, (age) => {
      banner.scale.x = Math.min(1, age / 0.35);
      node.alpha = age > 1.05 ? Math.max(0, 1 - (age - 1.05) / 0.35) : 1;
      node.y = baseY + Math.sin(age * 8) * 0.4;
    });
  }

  private showCheck(house: HouseEntry): void {
    const node = new Container();
    const ring = new Graphics().circle(0, 0, 9).fill({ color: 0x58c98a, alpha: 0.25 });
    const check = new Graphics()
      .moveTo(-4, 0)
      .lineTo(-1, 3.5)
      .lineTo(4.5, -4)
      .stroke({ width: 2.4, color: 0x9ff0bf, cap: 'round', join: 'round' });
    node.addChild(ring, check);
    node.x = house.x;
    const baseY = house.node.y - house.width * 0.55 - 14;
    node.y = baseY;
    this.addActor(node, 1.5, (age) => {
      node.y = baseY - Math.min(14, age * 16);
      node.alpha = age > 0.9 ? Math.max(0, 1 - (age - 0.9) / 0.6) : 1;
      ring.scale.set(1 + age * 0.6);
    });
  }

  private showRelease(house: HouseEntry): void {
    this.celebrate(house.building.repositoryId, true);
    this.spawnBurst(house, [0xfff3c4, 0xffd66b, 0xff8fb1, 0x9fd8ff], 26);
    this.spawnBurst(house, [0xffffff, 0xffd66b, 0xbff0d9], 18);
  }

  private spawnSnowflake(): void {
    const node = new Graphics().circle(0, 0, 0.9 + Math.random() * 0.9).fill(0xffffff, 0.75);
    node.x = Math.random() * this.sceneWidth;
    node.y = -4;
    this.fxLayer.addChild(node);
    this.sparks.push({
      node,
      vx: (Math.random() - 0.5) * 8,
      vy: 12 + Math.random() * 14,
      life: 0,
      maxLife: 8 + Math.random() * 4,
      spin: 0,
      gravity: 0,
    });
  }

  private spawnRainDrop(): void {
    const length = 7 + Math.random() * 5;
    const node = new Graphics();
    node.moveTo(0, 0).lineTo(-1.8, length).stroke({ color: 0xa9c6dd, width: 1, alpha: 0.45 });
    node.x = Math.random() * (this.sceneWidth + 40);
    node.y = -6;
    this.fxLayer.addChild(node);
    this.sparks.push({
      node,
      vx: -22,
      vy: 260 + Math.random() * 80,
      life: 0,
      maxLife: 2.4,
      spin: 0,
      gravity: 0,
    });
  }

  private spawnDust(x: number, y: number): void {
    for (let i = 0; i < 4; i += 1) {
      const node = new Graphics().circle(0, 0, 1.2 + Math.random()).fill(0xd8c8a8);
      node.x = x + (Math.random() - 0.5) * 6;
      node.y = y + (Math.random() - 0.5) * 4;
      this.fxLayer.addChild(node);
      this.sparks.push({
        node,
        vx: (Math.random() - 0.5) * 30,
        vy: -20 - Math.random() * 20,
        life: 0,
        maxLife: 0.4 + Math.random() * 0.25,
        spin: 0,
      });
    }
  }

  private spawnBurst(house: HouseEntry, palette: number[], count: number): void {
    for (let i = 0; i < count; i += 1) {
      const radius = 2 + Math.random() * 2.4;
      const node = new Graphics().circle(0, 0, radius).fill(palette[i % palette.length]);
      node.x = house.x + (Math.random() - 0.5) * house.width * 0.6;
      node.y = house.node.y - house.width * 0.6 - 10 + (Math.random() - 0.5) * 20;
      const angle = -Math.PI / 2 + (Math.random() - 0.5) * 2.4;
      const speed = 70 + Math.random() * 170;
      this.fxLayer.addChild(node);
      this.sparks.push({
        node,
        vx: Math.cos(angle) * speed,
        vy: Math.sin(angle) * speed,
        life: 0,
        maxLife: 0.8 + Math.random() * 0.6,
        spin: (Math.random() - 0.5) * 6,
      });
    }
  }

  resize(): void {
    if (!this.app) return;
    const width = this.container.clientWidth;
    const height = this.container.clientHeight;
    if (width === 0 || height === 0) return;
    this.sceneWidth = width;
    this.sceneHeight = height;
    this.app.renderer.resize(width, height);
    this.layout();
  }

  private rebuild(): void {
    if (!this.app || !this.state) return;
    for (const spark of this.sparks) spark.node.destroy();
    this.sparks = [];
    for (const actor of this.actors) actor.node.destroy({ children: true });
    this.actors = [];
    this.clearLayer(this.buildingLayer);
    this.clearLayer(this.decoLayer);
    this.clearLayer(this.villagerLayer);
    this.clearLayer(this.rareLayer);
    this.clearLayer(this.eventLayer);
    this.clearLayer(this.fogLayer);
    this.fogNodes = [];
    this.rareSprites.clear();
    this.houses = [];
    this.villagers = [];
    const previousBuildings = this.knownBuildings;
    const previousOpen = this.knownOpen;
    const previousPurchased = this.knownPurchased;
    this.knownBuildings = this.state.buildings.length;
    this.knownOpen = openPlotCount(this.state.buildings);
    this.knownPurchased = this.state.land?.plots ?? 0;
    this.layout();
    if (this.animations && previousBuildings > 0) {
      if (this.state.buildings.length > previousBuildings) {
        for (const house of this.houses.slice(previousBuildings)) {
          this.spawnFogPuffs(house.x, house.node.y - 26);
        }
      }
      if (this.knownOpen > previousOpen) {
        const x = this.plotXs[Math.max(0, this.knownOpen - 1)];
        if (x !== undefined) this.spawnFogPuffs(x, this.sceneHeight * 0.62 + 12);
      }
      if (this.knownPurchased > previousPurchased) {
        const x = this.plotXs[BASE_PLOTS + this.knownOpen + previousPurchased];
        if (x !== undefined) this.spawnFogPuffs(x, this.sceneHeight * 0.62 + 12);
      }
    }
    this.applyTickerState();
  }

  private clearLayer(layer: Container): void {
    for (const child of layer.removeChildren()) child.destroy({ children: true });
  }

  private layout(): void {
    if (!this.app || !this.state) return;
    const width = this.sceneWidth;
    const height = this.sceneHeight;
    if (width === 0 || height === 0) return;
    // Layout is also called on resize, so every visual layer is rebuilt from
    // scratch here; otherwise houses and villagers would be drawn twice.
    this.clearLayer(this.buildingLayer);
    this.clearLayer(this.decoLayer);
    this.clearLayer(this.villagerLayer);
    this.clearLayer(this.rareLayer);
    this.clearLayer(this.eventLayer);
    this.clearLayer(this.fogLayer);
    this.fogNodes = [];
    this.rareSprites.clear();
    this.houses = [];
    this.villagers = [];
    this.agents = [];
    this.agentsSignature = '';
    this.eventSprite = null;
    this.eventSignature = '';
    this.tint = seasonalTint(this.season);
    this.landscape = landscapeForState(this.state);
    this.contentWidth = this.computeContentWidth(width);
    this.drawSky(width, height);
    this.drawGround(width, height);
    this.drawLandmarks(width, height);
    this.drawDecorations(width, height);
    this.layoutHouses(width, height);
    this.drawReflections(height);
    this.drawWaterLife(width, height);
    this.drawSpecialization(width, height);
    this.drawOverlay(width, height);
    this.syncRareVillagers();
    this.syncSeasonal();
    this.syncEventSprite();
    this.placePet();
    this.clampScroll();
    this.app.render();
  }

  private syncSeasonal(): void {
    this.seasonalSprite?.destroy({ children: true });
    this.seasonalSprite = null;
    const seasonal = this.state?.seasonal;
    if (!seasonal || seasonal.collectedToday || seasonal.items.length === 0) return;
    const node = new Container();
    const glow = new Graphics();
    glow.circle(0, 0, 22).fill(0xffe6a3, 0.18);
    glow.circle(0, 0, 13).fill(0xffe6a3, 0.3);
    node.addChild(glow);
    const art = new Graphics();
    art.circle(0, 2, 5).fill(0xf2a7c3);
    art.circle(-4, -2, 4).fill(0xffd6e2);
    art.circle(4, -2, 4).fill(0xf58fb0);
    art.rect(-1, -13, 2, 7).fill(0x6f8f4f);
    art.ellipse(2, -12, 5, 2.4).fill(0x7fae5c);
    node.addChild(art);
    const label = new Text({
      text: `${seasonal.label}の実り`,
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: 10,
        fill: 0xfff2cc,
        stroke: { color: 0x1c2018, width: 3 },
      },
    });
    label.anchor.set(0.5, 1);
    label.y = -18;
    label.visible = !this.appreciation;
    node.addChild(label);
    node.x = this.sceneWidth - 148;
    node.y = Math.round(this.sceneHeight * 0.5) + 2;
    node.eventMode = 'static';
    node.hitArea = new Rectangle(-24, -30, 48, 52);
    node.cursor = 'pointer';
    node.on('pointertap', () => this.callbacks.onCollectSeasonal());
    this.overlay.addChild(node);
    this.seasonalSprite = node;
  }

  /**
   * A single landmark that makes the chosen city policy visible at a glance.
   * Kept to a handful of shapes so it never competes with the houses.
   */
  private drawSpecialization(width: number, height: number): void {
    const spec = this.state?.specialization ?? "none";
    if (spec === "none") return;
    const layer = this.decoLayer;
    const viewport = this.app?.screen.width ?? width;
    const x = Math.max(90, Math.min(viewport - 90, width - 90));
    const baseY = Math.round(height * 0.62) + 6;
    const dark = 0x2b2a3d;
    if (spec === "industry") {
      layer.addChild(
        new Graphics()
          .rect(x - 22, baseY - 26, 44, 26)
          .fill(0x4a4258)
          .rect(x - 22, baseY - 30, 44, 4)
          .fill(0x6b5f7a)
          .rect(x - 12, baseY - 46, 8, 20)
          .fill(dark)
          .rect(x + 6, baseY - 40, 6, 14)
          .fill(dark),
      );
      for (const [dx, dy, r] of [
        [-8, -52, 3.4],
        [-2, -58, 4.2],
        [5, -54, 3.2],
      ] as const) {
        layer.addChild(new Graphics().circle(x + dx, baseY + dy, r).fill(0x8d8798, 0.55));
      }
    } else if (spec === "academy") {
      layer.addChild(
        new Graphics()
          .rect(x - 18, baseY - 18, 36, 18)
          .fill(0x4a4258)
          .ellipse(x, baseY - 18, 18, 12)
          .fill(0x6f6785)
          .moveTo(x, baseY - 34)
          .lineTo(x, baseY - 28)
          .stroke({ color: 0xd9d2e6, width: 1.4 }),
      );
      layer.addChild(new Graphics().circle(x, baseY - 36, 2).fill(0xffe08a));
    } else if (spec === "commerce") {
      const stall = new Graphics();
      for (let i = 0; i < 3; i += 1) {
        stall
          .rect(x - 22 + i * 16, baseY - 18, 14, 18)
          .fill(0x5a4b3f)
          .rect(x - 22 + i * 16, baseY - 22, 14, 5)
          .fill(i % 2 === 0 ? 0xd96a5a : 0xf0d9a8);
      }
      layer.addChild(stall);
    } else if (spec === "ai") {
      const tower = new Graphics()
        .rect(x - 12, baseY - 58, 24, 58)
        .fill(0x30304a)
        .rect(x - 12, baseY - 58, 24, 58)
        .stroke({ color: 0x5ce1d0, width: 1, alpha: 0.6 });
      for (let i = 0; i < 5; i += 1) {
        tower.circle(x - 6 + (i % 2) * 12, baseY - 12 - i * 10, 1.6).fill(0x5ce1d0);
      }
      layer.addChild(tower);
    }
    const label = new Text({
      text: SPECIALIZATION_LABELS[spec] ?? "",
      style: {
        fontFamily: "Segoe UI, Yu Gothic UI, sans-serif",
        fontSize: 10,
        fontWeight: "700",
        fill: 0xe7e0f2,
        stroke: { color: 0x14170f, width: 2.5 },
      },
    });
    label.anchor.set(0.5);
    label.position.set(x, baseY + 10);
    label.visible = !this.appreciation;
    layer.addChild(label);
  }

  private horizonY(height: number): number {
    return Math.round(height * 0.62);
  }

  /** Height of the canal along the bottom edge (never dominant on short strips). */
  private waterHeight(height: number): number {
    return Math.max(16, Math.min(34, Math.round(height * 0.12)));
  }

  private waterlineY(height: number = this.sceneHeight): number {
    return height - this.waterHeight(height);
  }

  private drawSky(width: number, height: number): void {
    const palette = PALETTES[this.phase];
    const g = this.sky;
    g.clear();
    const horizon = this.horizonY(height);
    const waterline = this.waterlineY(height);
    const unit = Math.max(0.7, Math.min(1.35, height / 220));
    for (let i = 0; i < SKY_BANDS; i += 1) {
      const t = i / (SKY_BANDS - 1);
      const y0 = Math.round((horizon / SKY_BANDS) * i);
      const y1 = Math.round((horizon / SKY_BANDS) * (i + 1));
      const color =
        t < 0.62
          ? lerpColor(palette.top, palette.skyMid, t / 0.62)
          : lerpColor(palette.skyMid, palette.horizon, (t - 0.62) / 0.38);
      g.rect(0, y0, width, y1 - y0 + 1).fill(color);
    }

    // Sun, moon, stars and a few flat clouds keep the sky from being a flat band.
    if (this.phase === 'night') {
      for (let i = 0; i < 48; i += 1) {
        const sx = Math.round(backdropHash(i * 1.31) * width);
        const sy = Math.round(backdropHash(i * 2.73 + 5) * horizon * 0.56);
        const sr = backdropHash(i * 4.17 + 9) > 0.84 ? 1.4 : 0.9;
        g.circle(sx, sy, sr).fill(0xf5f0dc, 0.35 + backdropHash(i + 21) * 0.45);
      }
      const mx = Math.round(width * 0.84);
      const my = Math.max(22, Math.round(horizon * 0.22));
      g.circle(mx, my, 19).fill(0xf6f0d8, 0.04);
      g.circle(mx, my, 14).fill(0xf6f0d8, 0.04);
      g.circle(mx, my, 11).fill(0xf6f0d8, 0.92);
      g.circle(mx + 5, my - 3, 10).fill(palette.top, 0.95);
    } else {
      const sunX = Math.round(width * (this.phase === 'day' ? 0.8 : 0.72));
      const sunY =
        this.phase === 'day'
          ? Math.max(26, Math.round(horizon * 0.22))
          : Math.round(horizon - 16 * unit);
      const sunColor = this.phase === 'day' ? 0xfff3c4 : 0xffd59b;
      g.circle(sunX, sunY, this.phase === 'day' ? 28 : 38).fill(sunColor, 0.1);
      g.circle(sunX, sunY, this.phase === 'day' ? 13 : 15).fill(sunColor, 0.95);
      const cloud = (cx: number, cy: number, cw: number, alpha: number) => {
        const color = this.phase === 'day' ? 0xffffff : 0xf4c9a4;
        g.ellipse(cx, cy, cw, cw * 0.24).fill(color, alpha);
        g.ellipse(cx - cw * 0.35, cy + 2, cw * 0.45, cw * 0.2).fill(color, alpha * 0.9);
        g.ellipse(cx + cw * 0.4, cy + 3, cw * 0.4, cw * 0.18).fill(color, alpha * 0.85);
      };
      cloud(width * 0.2, Math.max(22, horizon * 0.2), 44, this.phase === 'day' ? 0.55 : 0.3);
      cloud(width * 0.47, Math.max(16, horizon * 0.12), 34, this.phase === 'day' ? 0.4 : 0.2);
      cloud(width * 0.9, Math.max(30, horizon * 0.3), 28, this.phase === 'day' ? 0.35 : 0.22);
    }

    // Layered hills: stepped columns match the rest of the pixel-art town.
    const colWidth = 12;
    for (let x = -colWidth; x < width + colWidth; x += colWidth) {
      const farH = (27 + Math.sin(x * 0.005 + 0.8) * 9 + Math.sin(x * 0.013 + 2.1) * 5) * unit;
      g.rect(x, Math.round(horizon - farH), colWidth + 1, Math.round(farH) + 4).fill(palette.hillFar);
    }
    for (let x = -colWidth; x < width + colWidth; x += colWidth) {
      const nearH = (14 + Math.sin(x * 0.007 + 3) * 7 + Math.sin(x * 0.019) * 3) * unit;
      g.rect(x, Math.round(horizon - nearH), colWidth + 1, Math.round(nearH) + 4).fill(palette.hillNear);
    }
    // A handful of dark trees scattered on the near hill.
    for (let i = 0; i < 26; i += 1) {
      const tx = Math.round(backdropHash(i * 1.9 + 3) * width);
      const ty = Math.round(horizon - (10 + backdropHash(i * 3.1 + 8) * 20) * unit);
      const th = Math.round((3 + backdropHash(i * 2.2) * 3) * unit);
      g.rect(tx, ty, 1, th + 2).fill(palette.hillNear, 0.9);
      g.circle(tx, ty, Math.max(2, th)).fill(palette.hillFar, 0.9);
    }

    const drawTownHouse = (
      x: number,
      base: number,
      w: number,
      h: number,
      roofH: number,
      seed: number,
      rows: number,
      cols: number,
      win: number,
    ) => {
      const wall = backdropHash(seed * 1.7 + 2) > 0.5 ? palette.townWall : palette.townWallAlt;
      const roof = backdropHash(seed * 2.3 + 7) > 0.55 ? palette.townRoof : palette.townRoofAlt;
      const top = base - h;
      const left = Math.round(x);
      g.rect(left, top, w, h + 2).fill(wall);
      g.rect(left, top, w, 1).fill(0x000000, 0.16);
      if (backdropHash(seed * 3.7 + 1) > 0.6) {
        g.rect(left + Math.round(w * 0.68), top - Math.round(roofH * 0.7), 3, Math.max(4, Math.round(roofH * 0.8))).fill(roof);
      }
      g.poly([
        left - 2, top,
        left + Math.round(w / 2), top - roofH,
        left + w + 2, top,
      ]).fill(roof);
      const cellW = w / (cols + 1);
      const cellH = h / (rows + 1);
      for (let row = 0; row < rows; row += 1) {
        for (let col = 0; col < cols; col += 1) {
          const lit = palette.lit && backdropHash(seed * 7.3 + row * 31 + col * 17) > 0.42;
          const wx = Math.round(left + cellW * (col + 1) - win / 2);
          const wy = Math.round(top + cellH * (row + 0.62));
          g.rect(wx, wy, win, Math.max(2, Math.round(win * 1.3))).fill(
            lit ? palette.window : palette.windowDim,
            lit ? 0.92 : 0.72,
          );
        }
      }
      if (backdropHash(seed * 5.1) > 0.5) {
        g.rect(left + Math.round(w * 0.3), top - Math.round(roofH * 0.75), 2, Math.max(3, Math.round(roofH * 0.6))).fill(palette.townWallAlt, 0.85);
      }
    };

    // Far row, then the clock tower, then the closer row so the tower reads as a landmark.
    // Early villages have gaps and shorter roofs; a city fills the ridge and adds spires.
    const plan = this.landscape;
    const farBase = Math.round(horizon - 32 * unit);
    let x = -6;
    let index = 0;
    while (x < width + 6) {
      const w = Math.round(18 + backdropHash(index * 1.1 + 3) * 12);
      const h = Math.round((14 + backdropHash(index * 2.9 + 7) * 10) * unit * plan.skylineScale);
      const roofH = Math.round((5 + backdropHash(index * 3.3 + 1) * 4) * unit * plan.skylineScale);
      if (backdropHash(index * 5.7 + 13) <= plan.skylineDensity) {
        drawTownHouse(x, farBase, w, h, roofH, index + 1, 1, 2, 2);
      }
      x += w + Math.round(1 + backdropHash(index * 4.7 + 2) * 3);
      index += 1;
    }
    if (plan.midRowScale > 0) {
      const midBase = Math.round(horizon - 13 * unit);
      x = -8;
      index = 0;
      while (x < width + 8) {
        const w = Math.round(24 + backdropHash(index * 1.27 + 31) * 14);
        const h = Math.round((19 + backdropHash(index * 2.3 + 51) * 13) * unit * plan.midRowScale);
        const roofH = Math.round((7 + backdropHash(index * 3.9 + 71) * 4) * unit * plan.midRowScale);
        if (backdropHash(index * 6.1 + 23) <= Math.min(1, plan.skylineDensity + 0.12)) {
          drawTownHouse(x, midBase, w, h, roofH, index + 101, 2, 2 + (index % 2), 2);
        }
        x += w + Math.round(2 + backdropHash(index * 4.1 + 91) * 4);
        index += 1;
      }
    }

    const towerX = Math.round(width * 0.56);
    if (plan.clockTower) {
      const towerW = Math.round(16 * Math.max(0.9, unit));
      const towerH = Math.round(46 * unit);
      const towerBase = Math.round(horizon - 3 * unit);
      const towerTop = towerBase - towerH;
      g.rect(towerX - Math.round(towerW / 2), towerTop, towerW, towerH + 2).fill(palette.towerWall);
      g.rect(towerX - Math.round(towerW / 2), towerTop, 2, towerH + 2).fill(0x000000, 0.14);
      g.rect(towerX - Math.round(towerW / 2) - 1, towerTop - 2, towerW + 2, 3).fill(palette.towerRoof);
      g.poly([
        towerX - Math.round(towerW / 2) - 2, towerTop - 1,
        towerX, towerTop - Math.round(18 * unit),
        towerX + Math.round(towerW / 2) + 2, towerTop - 1,
      ]).fill(palette.towerRoof);
      const clockY = towerTop + Math.round(12 * unit);
      if (palette.lit) g.circle(towerX, clockY, 15).fill(palette.window, 0.07);
      g.circle(towerX, clockY, 5).fill(palette.lit ? 0xffe3a0 : 0xf2ead6);
      g.circle(towerX, clockY, 5).stroke({ color: palette.towerRoof, width: 1 });
      g.moveTo(towerX, clockY).lineTo(towerX, clockY - 3).stroke({ color: 0x35302a, width: 1 });
      g.moveTo(towerX, clockY).lineTo(towerX + 2, clockY + 1).stroke({ color: 0x35302a, width: 1 });
      const bellY = towerTop + Math.round(towerH * 0.62);
      g.rect(towerX - 4, bellY, 3, Math.round(7 * unit)).fill(palette.lit ? palette.window : palette.windowDim, 0.88);
      g.rect(towerX + 1, bellY, 3, Math.round(7 * unit)).fill(palette.lit ? palette.window : palette.windowDim, 0.88);
    }
    if (plan.citySpire) {
      const spireX = Math.round(width * 0.31);
      const spireTop = Math.round(horizon - 76 * unit);
      g.rect(spireX, spireTop, Math.round(12 * unit), Math.round(56 * unit)).fill(palette.towerWall);
      g.rect(spireX - 2, spireTop - 3, Math.round(16 * unit), 4).fill(palette.towerRoof);
      g.poly([spireX - 3, spireTop - 2, spireX + Math.round(6 * unit), spireTop - Math.round(26 * unit), spireX + Math.round(15 * unit), spireTop - 2]).fill(palette.towerRoof);
      for (let row = 0; row < 3; row += 1) {
        for (let col = 0; col < 2; col += 1) {
          g.rect(spireX + Math.round(3 * unit) + col * Math.round(5 * unit), spireTop + Math.round(10 * unit) + row * Math.round(12 * unit), 2, 4)
            .fill(palette.lit ? palette.window : palette.windowDim, palette.lit ? 0.9 : 0.65);
        }
      }
    }

    // Quiet waterfront ground: stone quay, low embankment, canal.
    g.rect(0, horizon, width, waterline - horizon).fill(palette.quay);
    const gradientTop = horizon + Math.round((waterline - horizon) * 0.55);
    g.rect(0, gradientTop, width, waterline - gradientTop).fill(palette.quayDark, 0.32);
    g.rect(0, horizon, width, 2).fill(palette.quayLine, 0.3);
    const paverRows = 4;
    const paverSpan = Math.max(12, waterline - horizon - 6);
    for (let row = 0; row < paverRows; row += 1) {
      const y = horizon + Math.round((paverSpan / paverRows) * (row + 1));
      const rowH = Math.round(paverSpan / paverRows);
      g.rect(0, y, width, 1).fill(palette.quayLine, 0.2);
      for (let px = (row % 2) * 22; px < width; px += 44) {
        g.rect(Math.round(px), y - rowH, 1, rowH).fill(palette.quayLine, 0.16);
      }
    }
    const wallTop = waterline - 5;
    g.rect(0, wallTop, width, 7).fill(palette.quayDark);
    g.rect(0, wallTop, width, 2).fill(palette.quayLine, 0.32);
    for (let bx = 0; bx < width; bx += 26) {
      g.rect(bx, wallTop + 2, 1, 5).fill(0x000000, 0.18);
    }
    g.rect(0, waterline + 2, width, 2).fill(0x000000, 0.32);
    for (let i = 0; i < 5; i += 1) {
      const t = i / 4;
      const y0 = waterline + 2 + Math.round(((height - waterline - 2) / 5) * i);
      const y1 = waterline + 2 + Math.round(((height - waterline - 2) / 5) * (i + 1));
      g.rect(0, y0, width, y1 - y0 + 1).fill(lerpColor(palette.water, palette.waterDeep, t));
    }
    for (let i = 0; i < 40; i += 1) {
      const wx = Math.round(backdropHash(i * 1.7 + 11) * width);
      const wy = Math.round(waterline + 5 + backdropHash(i * 2.3 + 5) * Math.max(1, height - waterline - 8));
      const wl = Math.round(3 + backdropHash(i * 3.9 + 2) * 8);
      g.rect(wx, wy, wl, 1).fill(palette.waterLight, 0.1 + backdropHash(i * 5.1 + 4) * 0.2);
    }
    // A low stone footbridge ties the near bank to the old town.
    const bridgeSpan = Math.round(width * 0.16);
    const bridgeLeft = Math.round(width * 0.67);
    const bridgeDeck = waterline - 4;
    const bridgeArch = Math.round(bridgeSpan / 3);
    g.rect(bridgeLeft, bridgeDeck + 3, bridgeSpan, 7).fill(palette.quayDark);
    g.rect(bridgeLeft, bridgeDeck, bridgeSpan, 4).fill(palette.quayDark);
    g.rect(bridgeLeft, bridgeDeck + 2, bridgeSpan, 1).fill(0x000000, 0.22);
    g.rect(bridgeLeft, bridgeDeck - 2, bridgeSpan, 2).fill(palette.quayLine, 0.82);
    for (let i = 0; i <= 3; i += 1) {
      const px = bridgeLeft + bridgeArch * i;
      g.rect(px - 1, bridgeDeck - 4, 2, 5).fill(palette.quayLine, 0.86);
      g.rect(px - 2, bridgeDeck - 5, 4, 1).fill(palette.quayLine, 0.86);
    }
    const archColor = lerpColor(palette.water, palette.waterDeep, 0.25);
    for (let i = 0; i < 3; i += 1) {
      const cx = bridgeLeft + bridgeArch * (i + 0.5);
      g.ellipse(cx, bridgeDeck + 7, bridgeArch * 0.32, 5).fill(archColor);
    }
    const lampColor = palette.lit ? palette.window : palette.windowDim;
    for (const px of [bridgeLeft + 4, bridgeLeft + bridgeSpan - 4]) {
      if (palette.lit) g.circle(px, bridgeDeck - 7, 7).fill(palette.window, 0.1);
      g.rect(px - 1, bridgeDeck - 8, 2, 2).fill(lampColor, 0.95);
    }

    // Broken reflections of the big lights on the water.
    const lightX = Math.round(
      width * (this.phase === 'night' ? 0.84 : this.phase === 'day' ? 0.8 : 0.72),
    );
    const waterRoom = Math.max(2, height - waterline - 3);
    for (let k = 0; k < 5; k += 1) {
      const wy = waterline + 4 + Math.round((waterRoom / 5) * k);
      const ww = 5 + k * 2;
      const wx = lightX - Math.round(ww / 2) + Math.round(Math.sin(k * 2.1 + this.elapsed * 0.6) * 2);
      g.rect(wx, wy, ww, 1).fill(palette.waterLight, 0.16 + k * 0.03);
    }
    if (palette.lit && plan.clockTower) {
      const towerRefK = Math.min(3, Math.max(0, height - waterline - 5));
      for (let k = 0; k < towerRefK + 2; k += 1) {
        const wy = waterline + 5 + Math.round((waterRoom / 4) * k);
        if (wy >= height - 1) break;
        g.rect(towerX - 1 + Math.round(Math.sin(k * 1.7) * 1.5), wy, 2, 1).fill(palette.window, 0.16);
      }
    }
  }

  /** Rare structures appear with the age of the village, not with one repo. */
  private drawLandmarks(width: number, height: number): void {
    const built = unlockedLandmarks(this.state?.totals.commitsSeen ?? 0);
    if (built.length === 0) return;
    const palette = PALETTES[this.phase];
    const ridge = Math.round(height * 0.37);
    const slots = [0.1, 0.26, 0.9];
    const shade = lerpColor(palette.townWall, 0x000000, 0.2);
    const detail = lerpColor(palette.townWallAlt, 0x000000, 0.08);
    const glow = palette.lit ? 0xffe0a3 : 0xbfd8e8;
    built.forEach((landmark, index) => {
      const x = Math.round(width * slots[index]);
      const base = ridge + 6;
      if (landmark.id === 'library') {
        this.sky.rect(x, base - 18, 46, 18).fill(shade, 0.94);
        this.sky.rect(x - 3, base - 22, 52, 5).fill(shade, 0.94);
        for (let column = 0; column < 4; column += 1) {
          this.sky.rect(x + 4 + column * 11, base - 16, 5, 16).fill(detail, 0.94);
        }
        this.sky.rect(x + 18, base - 13, 8, 13).fill(glow, palette.lit ? 0.55 : 0.25);
      } else if (landmark.id === 'observatory') {
        this.sky.rect(x, base - 24, 30, 24).fill(shade, 0.94);
        this.sky.circle(x + 15, base - 24, 15).fill(shade, 0.94);
        this.sky.circle(x + 15, base - 26, 9).fill(detail, 0.94);
        this.sky.rect(x + 14, base - 46, 3, 14).fill(detail, 0.95);
      } else {
        this.sky.rect(x, base - 34, 34, 34).fill(shade, 0.94);
        for (let tooth = 0; tooth < 4; tooth += 1) {
          this.sky.rect(x - 2 + tooth * 9, base - 38, 6, 5).fill(shade, 0.94);
        }
        this.sky.rect(x + 26, base - 52, 2, 16).fill(detail, 0.95);
        this.sky.rect(x + 28, base - 52, 9, 5).fill(0xd34b4b, 0.9);
      }
    });
  }

  private drawGround(_width: number, height: number): void {
    // The quay and canal are painted as part of the fixed backdrop now; this
    // layer carries the streets and lamps that grow with the settlement.
    this.clearLayer(this.groundLayer);
    const palette = PALETTES[this.phase];
    const plan = this.landscape;
    const horizon = this.horizonY(height);
    const baseY = horizon + 30;
    const span = Math.max(this.contentWidth, this.sceneWidth);
    const top = baseY + 4;
    const g = new Graphics();
    if (plan.roadKind === 'path') {
      g.rect(0, top + 3, span, plan.roadWidth).fill(palette.quayLine, 0.22);
      for (let x = 10; x < span; x += 54) {
        g.ellipse(x, top + 5, 5, 1.8).fill(palette.quayLine, 0.3);
      }
    } else if (plan.roadKind === 'cobble') {
      g.rect(0, top + 1, span, plan.roadWidth).fill(palette.quayLine, 0.36);
      g.rect(0, top + 1, span, 1).fill(palette.quayLine, 0.5);
      g.rect(0, top + plan.roadWidth, span, 1).fill(0x000000, 0.24);
      for (let x = 0; x < span; x += 26) {
        g.rect(x, top + 3, 1, plan.roadWidth - 4).fill(palette.quayLine, 0.22);
      }
    } else {
      g.rect(0, top, span, plan.roadWidth).fill(palette.quayLine, 0.44);
      g.rect(0, top, span, 2).fill(palette.quayLine, 0.55);
      g.rect(0, top + plan.roadWidth - 2, span, 2).fill(0x000000, 0.26);
      for (let x = 14; x < span; x += 56) {
        g.rect(x, top + plan.roadWidth / 2 - 0.5, 24, 1).fill(palette.quayLine, 0.55);
      }
    }
    if (plan.lampSpacing > 0) {
      for (let x = 60; x < span; x += plan.lampSpacing) {
        const foot = top + 2;
        g.rect(x - 1, foot - 22, 2, 22).fill(0x3f3327, 0.85);
        if (palette.lit) g.circle(x, foot - 23, 10).fill(palette.window, 0.09);
        g.circle(x, foot - 23, 2.6).fill(palette.lit ? palette.window : palette.windowDim, 0.95);
        g.rect(x - 3, foot - 1, 6, 2).fill(0x3f3327, 0.85);
      }
    }
    this.groundLayer.addChild(g);
  }

  /** Public square after the plots: a fountain in a town, a monument in a city. */
  private drawPlaza(cx: number, baseY: number, width: number, plan: LandscapePlan): void {
    if (plan.plazaWidth <= 0) return;
    const palette = PALETTES[this.phase];
    const g = new Graphics();
    const y = baseY + 4;
    const h = Math.min(24, plan.roadWidth + 2);
    const left = cx - width / 2;
    g.roundRect(left, y, width, h, 4).fill(palette.quayLine, 0.32);
    g.roundRect(left, y, width, h, 4).stroke({ color: palette.quayLine, width: 1, alpha: 0.45 });
    for (let x = left + 8; x < left + width - 4; x += 14) {
      g.rect(x, y + 3, 1, h - 6).fill(palette.quayLine, 0.24);
    }
    if (plan.plazaKind === 'fountain') {
      g.ellipse(cx, y + h / 2 + 1, 14, 5.5).fill(palette.quayDark, 0.45);
      g.ellipse(cx, y + h / 2, 11, 4).fill(palette.waterLight, 0.65);
      g.rect(cx - 1.5, y + 4, 3, 7).fill(palette.quayLine, 0.8);
      g.circle(cx, y + 4, 2.4).fill(palette.lit ? palette.window : palette.windowDim, 0.9);
    } else {
      const top = y - 18;
      g.rect(cx - 9, y + h - 8, 18, 6).fill(palette.quayLine, 0.9);
      g.rect(cx - 5, top + 6, 10, 16).fill(palette.quayDark, 0.95);
      g.circle(cx, top, 3.6).fill(palette.lit ? palette.window : palette.windowDim, 0.95);
      g.rect(cx - 7, top - 2, 14, 2).fill(palette.quayLine, 0.8);
      if (plan.festivalLanterns) {
        for (const dx of [-22, 22]) {
          const lx = cx + dx;
          g.ellipse(lx, y - 4, 2.8, 3.6).fill(0xd95a4a, 0.95);
          g.circle(lx, y - 4, 7).fill(0xffc861, palette.lit ? 0.14 : 0.04);
        }
      }
    }
    if (plan.marketStalls > 0) {
      for (let i = 0; i < plan.marketStalls; i += 1) {
        const sx = left + 10 + i * 22;
        g.rect(sx - 4, y - 6, 10, 5).fill(i === 0 ? 0xd9d2c2 : 0xb64f45, 0.85);
        g.rect(sx - 5, y - 8, 12, 3).fill(i === 0 ? 0xb64f45 : 0xd9d2c2, 0.9);
      }
    }
    this.groundLayer.addChild(g);
  }

  /** Warm window and door lights mirrored in the canal below each house. */
  private drawReflections(height: number): void {
    this.clearLayer(this.reflectionLayer);
    const waterline = this.waterlineY(height);
    const room = height - waterline - 3;
    if (room < 3) return;
    const palette = PALETTES[this.phase];
    const g = new Graphics();
    for (const house of this.houses) {
      const level = house.building.level;
      const count = Math.min(3, 1 + Math.floor(level / 4));
      for (let i = 0; i < count; i += 1) {
        const seed = house.building.repositoryId * 0.37 + i * 1.9;
        const fx = house.x + (backdropHash(seed) - 0.5) * house.width * 0.62;
        const len = Math.min(
          room,
          4 + Math.round(backdropHash(seed + 5) * room * 0.5) + Math.min(level, 10),
        );
        const color = palette.lit ? palette.window : palette.waterLight;
        const alpha = palette.lit ? 0.2 + backdropHash(seed + 9) * 0.12 : 0.1;
        g.rect(Math.round(fx) - 1, waterline + 2, 2, len).fill(color, alpha);
        g.rect(Math.round(fx) - 4, waterline + 3, 8, Math.max(2, Math.round(len * 0.5))).fill(color, alpha * 0.45);
      }
    }
    this.reflectionLayer.addChild(g);
  }

  /** Reeds, a moored boat and slowly drifting glints on the canal. */
  private drawWaterLife(width: number, height: number): void {
    this.clearLayer(this.waterFx);
    this.waterMotes = [];
    this.boat = null;
    const waterline = this.waterlineY(height);
    const room = height - waterline;
    if (room < 10) return;
    const palette = PALETTES[this.phase];
    const reedColor =
      this.tint.foliage == null
        ? 0x2f5a34
        : lerpColor(this.tint.foliage, 0x000000, 0.35);
    const reeds = new Graphics();
    for (let i = 0; i < 5; i += 1) {
      const rh = Math.round(7 + backdropHash(i * 1.3 + 4) * Math.min(14, room - 4));
      const lx = 8 + i * 5;
      const rx = width - 10 - i * 5;
      reeds.rect(lx, height - rh, 1, rh).fill(reedColor, 0.9);
      reeds.rect(rx, height - rh - (i % 2), 1, rh + (i % 2)).fill(reedColor, 0.9);
      if (i % 2 === 0) {
        reeds.ellipse(lx + 2, height - rh + 2, 3, 1.3).fill(reedColor, 0.8);
        reeds.ellipse(rx - 2, height - rh + 2, 3, 1.3).fill(reedColor, 0.8);
      }
    }
    this.waterFx.addChild(reeds);
    for (let i = 0; i < 18; i += 1) {
      const w = 2 + Math.round(backdropHash(i * 1.7 + 3) * 4);
      const node = new Graphics().rect(-w / 2, 0, w, 1).fill(palette.waterLight);
      const baseX = Math.round(backdropHash(i * 2.9 + 13) * width);
      const baseY =
        waterline + 4 + Math.round(backdropHash(i * 2.3 + 7) * Math.max(1, room - 8));
      node.x = baseX;
      node.y = baseY;
      node.alpha = 0.25 + backdropHash(i * 3.1 + 2) * 0.3;
      this.waterFx.addChild(node);
      this.waterMotes.push({
        node,
        baseX,
        baseY,
        phase: backdropHash(i * 4.7 + 6) * 6.28,
        speed: 0.4 + backdropHash(i * 5.3 + 8) * 0.5,
        amp: 2 + backdropHash(i * 6.1 + 1) * 4,
      });
    }
    const boat = new Container();
    const hull = new Graphics();
    hull.roundRect(-14, -2, 28, 5, 2).fill(0x2c2219);
    hull.rect(-11, -4, 22, 2).fill(0x6a4a32);
    hull.rect(-8, -6, 13, 2).fill(0x4a3524);
    hull.rect(7, -8, 1, 6).fill(0x3a2e22);
    hull.circle(8, -9, 2).fill(palette.window, palette.lit ? 0.95 : 0.55);
    boat.addChild(hull);
    if (palette.lit) {
      boat.addChild(new Graphics().circle(8, -9, 8).fill(palette.window, 0.1));
    }
    const boatX = Math.min(width - 40, Math.max(40, width * 0.86));
    const boatY = Math.min(height - 5, waterline + Math.max(8, Math.round(room * 0.55)));
    boat.x = boatX;
    boat.y = boatY;
    this.waterFx.addChild(boat);
    this.boat = boat;
    this.boatBaseY = boatY;
  }

  private drawDecorations(width: number, height: number): void {
    const owned = new Set(this.state?.decorations ?? []);
    const palette = PALETTES[this.phase];
    const horizon = Math.round(height * 0.62);
    const waterline = this.waterlineY(height);
    /** Keep every decorative item on the quay instead of standing in the canal. */
    const settle = (offset: number) => Math.min(horizon + offset, waterline - 6);
    const layer = this.decoLayer;
    const tree = (g: Graphics, x: number, y: number, scale: number) => {
      const foliage = this.tint.foliage ?? 0x2f5a34;
      g.rect(x - 3 * scale, y - 26 * scale, 6 * scale, 26 * scale).fill(0x4a3625);
      g.circle(x, y - 34 * scale, 15 * scale).fill(foliage);
      g.circle(x - 10 * scale, y - 27 * scale, 11 * scale).fill(lerpColor(foliage, 0xffffff, 0.12));
      g.circle(x + 10 * scale, y - 27 * scale, 11 * scale).fill(lerpColor(foliage, 0x000000, 0.15));
    };
    const lamp = (g: Graphics, x: number, y: number, scale: number) => {
      g.rect(x - 2 * scale, y - 40 * scale, 4 * scale, 40 * scale).fill(0x33322c);
      g.rect(x - 8 * scale, y - 44 * scale, 16 * scale, 4 * scale).fill(0x33322c);
      g.circle(x, y - 38 * scale, 8 * scale).fill(0x33322c);
      g.circle(x, y - 38 * scale, 6 * scale).fill(palette.lit ? 0xffd98a : 0xe8e2cc, palette.lit ? 0.95 : 0.6);
      if (palette.lit) g.circle(x, y - 38 * scale, 22 * scale).fill(0xffc861, 0.12);
    };

    // Default scenery so the strip never looks empty. Not draggable.
    const base = new Graphics();
    tree(base, Math.max(28, width * 0.04), settle(20), 1.1);
    tree(base, Math.min(width - 30, width * 0.96), settle(26), 1.3);
    layer.addChild(base);

    const add = (
      id: string,
      draw: (g: Graphics) => void,
      minX: number,
      minY: number,
      maxX: number,
      maxY: number,
    ) => {
      const node = new Graphics();
      draw(node);
      const offset = this.decorationOffset(id);
      node.x = offset;
      node.eventMode = 'static';
      node.cursor = 'grab';
      node.hitArea = new Rectangle(
        minX,
        minY,
        Math.max(24, maxX - minX),
        Math.max(24, maxY - minY),
      );
      node.on('pointerdown', (event) => {
        if (this.clickThrough) return;
        this.beginDrag('decoration', id, node, event.clientX, offset);
      });
      layer.addChild(node);
      this.decoNodes.push({ id, node });
    };

    if (owned.has('lamp')) {
      add(
        'lamp',
        (g) => {
          lamp(g, width * 0.18, settle(60), 1);
          lamp(g, width * 0.72, settle(66), 1);
        },
        width * 0.18 - 30,
        horizon + 10,
        width * 0.72 + 30,
        settle(72),
      );
    }
    if (owned.has('tree')) {
      add(
        'tree',
        (g) => {
          tree(g, width * 0.28, settle(58), 1);
          tree(g, width * 0.55, settle(50), 0.85);
        },
        width * 0.28 - 28,
        horizon + 12,
        width * 0.55 + 28,
        settle(60),
      );
    }
    if (owned.has('bench')) {
      add(
        'bench',
        (g) => {
          const x = width * 0.45;
          const y = settle(84);
          g.rect(x - 22, y - 8, 44, 5).fill(0x8a5f36);
          g.rect(x - 22, y - 16, 44, 4).fill(0x9c6c3e);
          g.rect(x - 18, y - 8, 4, 10).fill(0x4a3a26);
          g.rect(x + 14, y - 8, 4, 10).fill(0x4a3a26);
        },
        width * 0.45 - 26,
        horizon + 64,
        width * 0.45 + 26,
        settle(96),
      );
    }
    if (owned.has('well')) {
      add(
        'well',
        (g) => {
          const x = width * 0.63;
          const y = settle(88);
          g.ellipse(x, y, 20, 7).fill(0x6c6a5e);
          g.rect(x - 16, y - 18, 5, 18).fill(0x6c6a5e);
          g.rect(x + 11, y - 18, 5, 18).fill(0x6c6a5e);
          g.poly([x - 24, y - 18, x, y - 34, x + 24, y - 18]).fill(0x7a4a33);
          g.circle(x, y - 3, 12).fill(0x243a4a);
        },
        width * 0.63 - 28,
        horizon + 50,
        width * 0.63 + 28,
        settle(98),
      );
    }
    if (owned.has('fountain')) {
      add(
        'fountain',
        (g) => {
          const x = width * 0.5;
          const y = settle(96);
          g.ellipse(x, y, 30, 10).fill(0x8d8a7a);
          g.ellipse(x, y - 2, 25, 7).fill(0x4f7d96);
          g.rect(x - 4, y - 22, 8, 20).fill(0x8d8a7a);
          g.circle(x, y - 26, 7).fill(0x6fa3bd, 0.9);
        },
        width * 0.5 - 34,
        horizon + 58,
        width * 0.5 + 34,
        settle(108),
      );
    }
    if (owned.has('signpost')) {
      add(
        'signpost',
        (g) => {
          const x = width * 0.1;
          const y = settle(50);
          g.rect(x - 2, y - 30, 4, 30).fill(0x6b4c30);
          g.rect(x - 14, y - 38, 30, 12).fill(0x8a5f36);
          g.rect(x - 10, y - 35, 18, 2).fill(0xe3d6b4, 0.7);
        },
        width * 0.1 - 18,
        horizon + 8,
        width * 0.1 + 20,
        settle(54),
      );
    }
    if (owned.has('flowerbed')) {
      add(
        'flowerbed',
        (g) => {
          for (let i = 0; i < 7; i += 1) {
            const x = width * 0.34 + i * 14;
            const y = settle(112);
            g.rect(x, y, 2, 8).fill(0x2f5a34);
            g.circle(x + 1, y - 2, 3).fill([0xd96f7a, 0xe0b34c, 0xb48ad4][i % 3]);
          }
        },
        width * 0.34 - 6,
        horizon + 100,
        width * 0.34 + 102,
        settle(124),
      );
    }
    if (owned.has('flag')) {
      add(
        'flag',
        (g) => {
          const x = width * 0.87;
          const y = settle(44);
          g.rect(x - 2, y - 52, 4, 52).fill(0x5a5346);
          g.poly([x + 2, y - 52, x + 30, y - 45, x + 2, y - 38]).fill(0xc2564b);
        },
        width * 0.87 - 8,
        horizon - 12,
        width * 0.87 + 34,
        settle(48),
      );
    }
    if (owned.has('lantern')) {
      add(
        'lantern',
        (g) => {
          const x = width * 0.3;
          const y = settle(74);
          g.rect(x - 1, y - 34, 2, 34).fill(0x4a3a26);
          g.roundRect(x - 8, y - 34, 16, 12, 3).fill(0xc2564b);
          g.circle(x, y - 28, 14).fill(0xffc861, palette.lit ? 0.16 : 0.05);
        },
        width * 0.3 - 18,
        horizon + 34,
        width * 0.3 + 18,
        settle(78),
      );
    }
  }

  private drawPlot(x: number, baseY: number, open: boolean, index: number, text?: string): void {
    const width = PLOT_WIDTH;
    const height = 78;
    const top = baseY - height + 12;
    const node = new Container();
    const g = new Graphics();
    g.roundRect(-width / 2, top, width, height, 8).fill(open ? 0x2f3542 : 0x0b0e14, open ? 0.45 : 0.6);
    g.roundRect(-width / 2, top, width, height, 8).stroke({
      color: 0x8a7351,
      width: 1,
      alpha: open ? 0.65 : 0.22,
    });
    if (open) {
      g.moveTo(-width / 2 + 12, top + height - 14)
        .lineTo(width / 2 - 12, top + height - 14)
        .stroke({ color: 0x9d8a66, width: 1, alpha: 0.5 });
      g.rect(-3, top + height - 30, 6, 16).fill(0x6d5a3e, 0.9);
      g.rect(-11, top + height - 34, 22, 8).fill(0x7d6a4a, 0.9);
    } else {
      g.circle(-14, top + 30, 15).fill(0x3a4256, 0.22);
      g.circle(13, top + 46, 19).fill(0x2a3243, 0.26);
      g.circle(-2, top + 60, 12).fill(0x353e52, 0.2);
    }
    const label = new Text({
      text: text ?? (open ? '新しい区画' : '？'),
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: open ? 9 : 14,
        fill: open ? 0xdcc9a6 : 0x9aa3ad,
        stroke: { color: 0x0b0e14, width: 3 },
      },
    });
    label.anchor.set(0.5);
    label.y = top + height / 2 - (open ? 8 : 0);
    label.alpha = open ? 0.85 : 0.45;
    label.visible = !this.appreciation;
    node.addChild(g, label);
    node.x = x;
    this.fogLayer.addChild(node);
    this.fogNodes.push({ node, phase: index * 1.9 });
  }

  private spawnFogPuffs(x: number, y: number): void {
    if (!this.app) return;
    for (let index = 0; index < 8; index += 1) {
      const puff = new Graphics();
      puff.circle(0, 0, 6 + (index % 3) * 3).fill(0xb9c6d8, 0.32);
      puff.x = x + ((index % 4) - 1.5) * 14;
      puff.y = y + ((index % 3) - 1) * 8;
      this.fxLayer.addChild(puff);
      this.puffs.push({
        node: puff,
        vx: ((index % 5) - 2) * 4,
        vy: -14 - (index % 3) * 6,
        life: 1.6,
      });
    }
  }

  /** Village length in pixels, including custom placements. */
  private computeContentWidth(width: number): number {
    const buildings = this.state?.buildings ?? [];
    const widths = buildings.map((b) => 58 + Math.min(b.level, 10) * 3.4);
    const total = widths.length
      ? widths.reduce((sum, w) => sum + w + 26, 0) - 26
      : 0;
    const span = plotSpan(totalPlotCount(buildings, this.state?.land?.plots ?? 0));
    const plaza = this.landscape.plazaWidth > 0 ? this.landscape.plazaWidth + 18 : 0;
    const block = total + (buildings.length ? 26 : 0) + span + plaza;
    const base = Math.max(block, width - 48);
    let content = base;
    buildings.forEach((building, index) => {
      if (building.position == null) return;
      content = Math.max(content, building.position * base + widths[index] / 2 + 24);
    });
    return content;
  }

  private decorationOffset(id: string): number {
    const decoration = this.state?.catalog.find((item) => item.id === id);
    if (decoration?.position == null) return 0;
    return decoration.position * this.contentWidth;
  }

  private beginDrag(
    kind: 'building' | 'decoration',
    refId: string,
    node: Container,
    clientX: number,
    startNodeX: number,
  ): void {
    if (this.clickThrough) return;
    this.drag = { kind, refId, node, startClientX: clientX, startNodeX, moved: false };
    this.suppressClick = true;
  }

  private updateDrag(clientX: number): void {
    if (!this.drag) return;
    const delta = clientX - this.drag.startClientX;
    if (Math.abs(delta) > 3) this.drag.moved = true;
    this.drag.node.x = Math.min(
      Math.max(this.drag.startNodeX + delta, 0),
      this.contentWidth,
    );
  }

  private endDrag(): void {
    const drag = this.drag;
    this.drag = null;
    if (!drag) return;
    if (drag.moved && this.contentWidth > 0) {
      const fraction = drag.node.x / this.contentWidth;
      this.callbacks.onPlace(drag.kind, drag.refId, Math.min(Math.max(fraction, 0), 1));
    }
    setTimeout(() => (this.suppressClick = false), 200);
  }

  private layoutHouses(width: number, height: number): void {
    if (!this.state) return;
    const buildings = this.state.buildings;
    const horizon = Math.round(height * 0.62);
    const baseY = horizon + 30;
    const gap = 26;
    const widths = buildings.map((b) => 58 + Math.min(b.level, 10) * 3.4);
    const total = buildings.length
      ? widths.reduce((sum, w) => sum + w + gap, 0) - gap
      : 0;
    const contentWidth = this.contentWidth;
    this.maxScroll = Math.max(0, contentWidth - width + 48);
    const open = openPlotCount(buildings);
    const purchased = this.state.land?.plots ?? 0;
    const plots = BASE_PLOTS + open + purchased;
    const span = plotSpan(plots);
    const plan = this.landscape;
    const plazaExtra = plan.plazaWidth > 0 ? plan.plazaWidth + 18 : 0;
    const block = total + (buildings.length ? gap : 0) + span + plazaExtra;
    this.plotXs = [];
    const startX = block < width - 48 ? (width - block) / 2 : 24;
    let x = startX;
    buildings.forEach((building, index) => {
      const houseWidth = widths[index];
      const custom = building.position;
      const cx =
        custom == null
          ? x + houseWidth / 2
          : Math.min(
              Math.max(custom * contentWidth, houseWidth / 2 + 2),
              contentWidth - houseWidth / 2 - 2,
            );
      const node = this.drawHouse(building, houseWidth, baseY);
      node.x = cx;
      node.y = baseY;
      node.eventMode = 'static';
      node.cursor = 'pointer';
      node.on('pointerover', (event) => {
        this.hovered = building;
        this.callbacks.onHover(building, event.clientX, event.clientY);
      });
      node.on('pointerout', () => {
        if (this.hovered === building) this.hovered = null;
        this.callbacks.onHover(null, 0, 0);
      });
      node.on('pointertap', () => {
        if (this.suppressClick) return;
        this.callbacks.onSelect(building);
      });
      node.on('pointerdown', (event) => {
        if (this.clickThrough) return;
        this.beginDrag('building', String(building.repositoryId), node, event.clientX, cx);
      });
      this.buildingLayer.addChild(node);
      this.houses.push({ building, node, x: cx, width: houseWidth });
      this.spawnVillagers(building, cx, baseY, node);
      if (custom == null) x += houseWidth + gap;
    });
    const plotStart = startX + total + (buildings.length ? gap : 0);
    for (let index = 0; index < plots; index += 1) {
      const plotX = plotStart + index * (PLOT_WIDTH + PLOT_GAP);
      this.plotXs.push(plotX);
      const plotLabel =
        index < open ? '新しい区画' : index < open + purchased ? '土地' : '？';
      this.drawPlot(plotX, baseY, index < open + purchased, index, plotLabel);
    }
    if (plan.plazaWidth > 0) {
      const plazaLeft = plotStart + span + 18;
      this.drawPlaza(plazaLeft + plan.plazaWidth / 2, baseY, plan.plazaWidth, plan);
    }
    this.scrollX = Math.max(0, Math.min(this.scrollX, this.maxScroll));
    this.stageRoot.x = -this.scrollX;
    this.drawAgents(width, height, baseY);
  }

  /** Named agents walk between their house and the quay with their signal state. */
  private drawAgents(width: number, _height: number, baseY: number): void {
    if (!this.state) return;
    const agents = this.state.agents.filter((agent) => !agent.retiredAt);
    const signature = JSON.stringify(
      agents.map((a) => [a.id, a.name, a.repositoryId, a.job, a.level]),
    );
    if (signature === this.agentsSignature) return;
    this.agentsSignature = signature;
    for (const sprite of this.agents) sprite.node.destroy({ children: true });
    this.agents = [];
    if (agents.length === 0) return;
    // Beyond the cap the street would be wall-to-wall people; keep the first
    // residents and say how many more are in the village.
    const visible = agents.slice(0, MAX_AGENT_SPRITES);
    const overflow = agents.length - visible.length;
    const repoTotals = new Map<number, number>();
    for (const agent of visible) {
      if (agent.repositoryId == null) continue;
      repoTotals.set(agent.repositoryId, (repoTotals.get(agent.repositoryId) ?? 0) + 1);
    }
    const repoServed = new Map<number, number>();
    const nowSec = Date.now() / 1000;
    visible.forEach((agent: Agent, index: number) => {
      const house = agent.repositoryId
        ? this.houses.find((entry) => entry.building.repositoryId === agent.repositoryId)
        : undefined;
      const total = agent.repositoryId != null ? repoTotals.get(agent.repositoryId) ?? 1 : 1;
      const slot = agent.repositoryId != null ? repoServed.get(agent.repositoryId) ?? 0 : index;
      if (agent.repositoryId != null) repoServed.set(agent.repositoryId, slot + 1);
      const spread = (slot - (total - 1) / 2) * Math.min(13, Math.max(8, (house?.width ?? 40) / 5));
      const homeX = house
        ? Math.max(14, Math.min(width - 14, house.x + spread))
        : ((index + 0.5) / visible.length) * Math.max(width - 120, 160) + 60;
      const workX = house
        ? Math.max(14, Math.min(width - 14, house.x + spread * 0.8))
        : homeX;
      const restX = house
        ? Math.max(14, Math.min(width - 14, house.x + house.width * 0.52 + spread * 0.5))
        : homeX;
      const life = agentLifeState(agent, nowSec);
      const working = life === 'working';
      const resting = life === 'resting';
      const targetX = working ? workX : resting ? restX : homeX;
      const node = new Container();
      const look = villagerLook({
        id: agent.id,
        name: agent.name,
        job: agent.job,
        level: agent.level,
      });
      const art = this.drawVillagerArt(look, agent.level, resting, working);
      node.addChild(art.body);
      const label = new Text({
        text: agent.name,
        style: {
          fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
          fontSize: 13,
          fontWeight: '700',
          fill:
            life === 'unknown' || life === 'disconnected'
              ? 0x8d949e
              : agentStatusColor(working ? 'working' : resting ? 'resting' : 'idle'),
          stroke: { color: 0x14170f, width: 2.5 },
        },
      });
      label.anchor.set(0.5, 1);
      label.y = -27;
      label.visible = !this.appreciation;
      const plate = new Graphics();
      plate
        .roundRect(-label.width / 2 - 6, label.y - label.height - 3, label.width + 12, label.height + 5, 5)
        .fill({ color: 0x14170f, alpha: 0.62 });
      plate.visible = !this.appreciation;
      node.addChild(plate, label);
      node.eventMode = 'static';
      node.cursor = 'pointer';
      node.hitArea = new Rectangle(-18, -48, 36, 54);
      node.on('pointertap', () => {
        if (this.suppressClick) return;
        this.greetAgent(agent.id);
      });
      node.x = targetX;
      node.alpha = life === 'unknown' || life === 'disconnected' ? 0.62 : 1;
      const groundY = baseY;
      node.y = groundY - (resting ? 1 : 4);
      this.villagerLayer.addChild(node);
      this.agents.push({
        node,
        homeX,
        workX,
        restX,
        targetX,
        groundY,
        baseY: groundY - (resting ? 1 : 4),
        phase: index * 1.7,
        working,
        resting,
        id: agent.id,
        status: agent.status,
        mood: villagerMood(working ? 'working' : resting ? 'resting' : 'idle'),
        activity: agent.activity ?? 0,
        level: agent.level,
        sparkTimer: 0.6 + Math.random() * 1.4,
        ambientTimer: 1.2 + Math.random() * 1.8,
        laptop: art.laptop,
        bubbleLift: AGENT_BUBBLE_LIFT,
      });
    });
    if (overflow > 0) {
      const more = new Text({
        text: `ほか ${overflow} 人`,
        style: {
          fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
          fontSize: 11,
          fill: 0xd8d2c2,
          stroke: { color: 0x14170f, width: 3 },
        },
      });
      more.anchor.set(1, 1);
      more.visible = !this.appreciation;
      more.x = Math.min(width - 8, this.scrollX + this.sceneWidth - 8);
      more.y = baseY - 34;
      this.villagerLayer.addChild(more);
    }
  }

  /**
   * Cosmetic villager art: a larger body with a stable, name-derived look
   * (skin, hair, coat, build) plus a profession hat, prop and badge.
   */
  private drawVillagerArt(
    look: VillagerLook,
    level: number,
    resting: boolean,
    working: boolean,
  ): { body: Container; laptop: Container | null } {
    const g = new Graphics();
    const drop = resting ? 3 : 0;
    const headY = -16.8 + drop;
    const torsoTop = -12.6 + drop;
    g.ellipse(0, 2.6, 7.6, 2.4).fill({ color: 0x000000, alpha: 0.24 });
    // Feathered hair sits behind the shoulders.
    if (look.hairStyle === 'long') {
      g.roundRect(-5.1, headY - 4.4, 10.2, 11.4, 3.6).fill(look.hair);
    } else if (look.hairStyle === 'ponytail') {
      g.circle(5.6, headY - 0.4, 2.7).fill(look.hair);
    } else if (look.hairStyle === 'bun') {
      g.circle(0, headY - 5.8, 2.6).fill(look.hair);
    }
    if (resting) {
      g.roundRect(-4.2, 0.6, 3.6, 2.0, 1).fill(look.legs);
      g.roundRect(0.6, 0.6, 3.6, 2.0, 1).fill(look.legs);
    } else {
      g.roundRect(-3.5, -3.4, 2.8, 5.6, 1).fill(look.legs);
      g.roundRect(0.7, -3.4, 2.8, 5.6, 1).fill(look.legs);
      g.roundRect(-3.8, 1.2, 3.4, 2.0, 0.9).fill(0x26221c);
      g.roundRect(0.4, 1.2, 3.4, 2.0, 0.9).fill(0x26221c);
    }
    // Arms first so the coat overlaps the shoulders.
    g.roundRect(-6.5, torsoTop + 0.8, 2.3, 6.3, 1.1).fill(look.coat);
    g.roundRect(4.2, torsoTop + 0.8, 2.3, 6.3, 1.1).fill(look.coat);
    g.roundRect(-4.8, torsoTop, 9.6, 9.9, 2.5).fill(look.coat);
    g.rect(-4.8, torsoTop + 6.9, 9.6, 1.2).fill(look.accent, 0.85);
    g.circle(0, torsoTop + 3.0, 0.7).fill(look.accent);
    g.circle(0, torsoTop + 5.2, 0.7).fill(look.accent);
    g.circle(-5.4, torsoTop + 7.5, 1.4).fill(look.skin);
    g.circle(5.4, torsoTop + 7.5, 1.4).fill(look.skin);
    if (look.accessory === 'apron') {
      g.roundRect(-3.2, torsoTop + 1.7, 6.4, 7.0, 1.3).fill(look.accent, 0.92);
      g.moveTo(-2.5, torsoTop + 1.7).lineTo(-1.6, torsoTop + 0.1).stroke({ width: 0.9, color: look.accent });
      g.moveTo(2.5, torsoTop + 1.7).lineTo(1.6, torsoTop + 0.1).stroke({ width: 0.9, color: look.accent });
    } else if (look.accessory === 'satchel') {
      g.moveTo(-4.0, torsoTop + 0.9).lineTo(4.4, torsoTop + 6.7).stroke({ width: 1.5, color: 0x7a5a34 });
      g.roundRect(3.0, torsoTop + 6.0, 3.9, 4.2, 1.2).fill(0x7a5a34);
      g.rect(3.5, torsoTop + 7.3, 3.0, 0.8).fill(0xc9a06a);
    }
    if (look.hat === 'bandana' || look.hat === 'cap') {
      g.rect(4.7, torsoTop + 6.2, 1.2, 4.4).fill(0x8a6a45);
      g.roundRect(3.7, torsoTop + 5.6, 3.2, 1.8, 0.5).fill(0x9aa3ad);
    }
    if (level >= 5) {
      g.circle(0, torsoTop + 4.2, 1.35).fill(0xe6b84a).stroke({ width: 0.6, color: 0x7a4f18 });
      if (level >= 10) {
        g.star(5.1, torsoTop - 0.1, 2.4, 1.1, 4).fill(0xffd166);
      }
    }
    // Head, ears and face.
    g.circle(0, headY, 4.5).fill(look.skin);
    g.circle(-4.2, headY + 0.3, 1.0).fill(look.skin);
    g.circle(4.2, headY + 0.3, 1.0).fill(look.skin);
    if (look.hairStyle !== 'bald') {
      g.moveTo(-4.6, headY);
      g.arc(0, headY, 4.6, Math.PI, 0);
      g.closePath();
      g.fill(look.hair);
      if (look.hairStyle === 'spiky') {
        g.poly([-3.2, headY - 3.4, -2.0, headY - 7.0, -0.8, headY - 4.0]).fill(look.hair);
        g.poly([-0.4, headY - 4.4, 1.0, headY - 7.6, 2.2, headY - 4.2]).fill(look.hair);
        g.poly([2.6, headY - 3.4, 3.8, headY - 6.2, 4.7, headY - 2.8]).fill(look.hair);
      } else if (look.hairStyle === 'long' || look.hairStyle === 'ponytail') {
        g.roundRect(-5.0, headY - 0.6, 1.7, 4.4, 0.8).fill(look.hair);
        g.roundRect(3.3, headY - 0.6, 1.7, 4.4, 0.8).fill(look.hair);
      } else if (look.hairStyle === 'short') {
        g.rect(-4.0, headY - 1.8, 8.0, 1.2).fill(look.hair);
      }
    }
    g.circle(-1.7, headY + 0.3, 0.55).fill(0x2b241c);
    g.circle(1.7, headY + 0.3, 0.55).fill(0x2b241c);
    if (look.accessory === 'glasses') {
      g.circle(-1.7, headY + 0.3, 1.55).stroke({ width: 0.8, color: 0x23252b });
      g.circle(1.7, headY + 0.3, 1.55).stroke({ width: 0.8, color: 0x23252b });
      g.moveTo(-0.2, headY + 0.3).lineTo(0.2, headY + 0.3).stroke({ width: 0.8, color: 0x23252b });
    }
    if (look.accessory === 'scarf') {
      g.roundRect(-4.3, headY + 4.1, 8.6, 2.2, 1.0).fill(look.accent);
      g.roundRect(1.8, headY + 5.6, 2.2, 3.4, 0.9).fill(look.accent);
    }
    if (look.hat === 'bandana') {
      g.roundRect(-4.7, headY - 3.7, 9.4, 2.7, 1.2).fill(look.accent);
      g.circle(-4.7, headY - 2.6, 1.0).fill(look.accent);
      g.circle(4.7, headY - 2.6, 1.0).fill(look.accent);
    } else if (look.hat === 'cap') {
      g.roundRect(-4.5, headY - 5.0, 9.0, 3.8, 1.8).fill(look.accent);
      g.roundRect(2.4, headY - 2.4, 3.8, 1.4, 0.7).fill(look.accent);
    } else if (look.hat === 'scholar') {
      g.rect(-3.5, headY - 4.8, 7.0, 2.6).fill(0x2f2f3b);
      g.poly([-6.4, headY - 4.8, 0, headY - 6.8, 6.4, headY - 4.8, 0, headY - 3.2]).fill(0x24242e);
      g.moveTo(4.8, headY - 4.8).lineTo(5.4, headY - 1.2).stroke({ width: 0.8, color: 0xe0b34c });
      g.circle(5.4, headY - 1.0, 0.9).fill(0xe0b34c);
    } else if (look.hat === 'explorer') {
      g.ellipse(0, headY - 3.4, 6.8, 1.9).fill(0x7a5a34);
      g.roundRect(-3.9, headY - 6.6, 7.8, 3.6, 1.6).fill(0x8a6a45);
      g.rect(-3.9, headY - 4.6, 7.8, 1.0).fill(look.accent);
    }
    const body = new Container();
    body.addChild(g);
    body.scale.y = look.height;
    let laptop: Container | null = null;
    if (working) {
      const laptopGraphics = new Graphics();
      laptopGraphics.rect(3.6, -7.0, 1.4, 4.2).fill(0x8a6a45);
      laptopGraphics.rect(3.0, -9.2, 5.8, 2.4).fill(0x9aa3ad);
      laptop = new Container();
      laptop.addChild(laptopGraphics);
      body.addChild(laptop);
    }
    return { body, laptop };
  }

  private drawHouse(building: Building, width: number, _baseY: number): Container {
    const palette = PALETTES[this.phase];
    const lang = LANGUAGES[languageKey(building.language)] ?? LANGUAGES.other;
    const level = Math.max(0, Math.min(building.level, 12));
    const tier = houseTier(level);
    const milestones = houseMilestones(level);
    const w = width;
    const h = 44 + Math.min(level, 10) * 4.8 + (tier === 3 ? 7 : tier === 4 ? 4 : 0);
    const left = -w / 2;
    const roofHeight = 20 + Math.min(level, 10) * 1.5 + (tier === 4 ? 4 : 0);
    const roofTop = -h - roofHeight;
    const node = new Container();
    const g = new Graphics();

    // ground shadow + stone foundation
    g.ellipse(0, -1, w * 0.64, 4).fill(0x000000, 0.22);
    g.roundRect(left - 5, -7, w + 10, 9, 2).fill(0x50493c);
    g.roundRect(left - 2, -10, w + 4, 3, 1).fill(0x6a6157, 0.9);

    // walls
    g.roundRect(left, -h, w, h, 3).fill(lang.body);
    g.rect(left, -h, 3, h).fill(lang.roof, 0.4);
    g.rect(left + w - 3, -h, 3, h).fill(lang.roof, 0.4);
    if (tier >= 2) {
      g.rect(left, -h * 0.52, w, 2).fill(lang.roof, 0.55);
      g.rect(left + 2, -h * 0.52 - 1.6, w - 4, 1.2).fill(0xffffff, 0.18);
    }
    if (tier >= 3) {
      g.rect(left, -h * 0.79, w, 1.4).fill(lang.roof, 0.45);
    }

    // roof silhouette keeps the language style
    if (lang.style === 'dome') {
      g.moveTo(left - 5, -h);
      g.arc(0, -h, w / 2 + 5, Math.PI, 0);
      g.lineTo(w / 2 + 5, -h);
      g.closePath();
      g.fill(lang.roof);
    } else if (lang.style === 'flat') {
      g.roundRect(left - 3, -h - roofHeight * 0.55, w + 6, roofHeight * 0.55, 2).fill(lang.roof);
      g.rect(left + w * 0.62, -h - roofHeight * 1.15, w * 0.16, roofHeight * 0.7).fill(0x6a6157);
      g.rect(left + w * 0.62 - 2, -h - roofHeight * 1.2, w * 0.16 + 4, 4).fill(0x514a42);
    } else if (lang.style === 'wide') {
      g.poly([left - 9, -h, 0, roofTop, w / 2 + 9, -h]).fill(lang.roof);
      g.rect(left - 6, -h - 2, w + 12, 5).fill(0xe0b34c, 0.85);
      g.rect(left - 6, -h + 3, w + 12, 1.2).fill(0x000000, 0.25);
    } else {
      g.poly([left - 6, -h, 0, roofTop, w / 2 + 6, -h]).fill(lang.roof);
    }

    // tier 3 gets an attic room, tier 4 a tower and spire
    if (tier === 3) {
      const attic = w * 0.46;
      g.roundRect(-attic / 2, roofTop - 3, attic, 12, 2).fill(lang.body);
      g.rect(-attic / 2 + 3, roofTop - 1, attic - 6, 3).fill(lang.roof, 0.55);
      g.rect(-2.4, roofTop - 2, 4.8, 5).fill(0xffd07a, palette.lit ? 0.95 : 0.45);
    }
    if (tier === 4) {
      g.rect(-w * 0.15, roofTop - 12, w * 0.3, 14).fill(lang.body);
      g.rect(-w * 0.15, roofTop - 12, w * 0.3, 2).fill(lang.roof, 0.7);
      g.poly([-w * 0.19, roofTop - 12, 0, roofTop - 24, w * 0.19, roofTop - 12]).fill(lang.roof);
      g.rect(-0.7, roofTop - 24, 1.4, 8).fill(0xe0b34c, 0.9);
    }

    // windows: more light as the house grows
    const windowColor = palette.lit ? 0xffd07a : 0xa8d3e8;
    const windowAlpha = palette.lit ? 0.96 : 0.72;
    const columns = houseWindowCount(level);
    const rows = tier >= 2 ? 2 : 1;
    const windowSize = Math.max(4.5, w * 0.085);
    const span = w * 0.7;
    for (let row = 0; row < rows; row += 1) {
      const y = row === 0 ? -h + 9 : -h * 0.5 + 3;
      for (let i = 0; i < columns; i += 1) {
        const x =
          columns === 1
            ? -windowSize / 2
            : -span / 2 + (span / (columns - 1)) * i - windowSize / 2;
        g.rect(x - 0.7, y - 0.7, windowSize + 1.4, 1.3).fill(lang.roof, 0.8);
        g.rect(x, y, windowSize, windowSize).fill(windowColor, windowAlpha);
        if (palette.lit) {
          g.rect(x + windowSize * 0.62, y, windowSize * 0.14, windowSize).fill(0x9a6a2e, 0.5);
        }
      }
    }
    if (palette.lit) {
      g.circle(0, -h * 0.52, Math.max(14, w * 0.34)).fill(0xffc861, 0.055);
    }

    // door and porch lamp
    const doorW = Math.max(9, w * 0.16);
    g.roundRect(-doorW / 2, -18, doorW, 18, 1).fill(lang.door);
    g.rect(-doorW / 2 - 1, -19, doorW + 2, 2).fill(lang.roof, 0.8);
    g.circle(doorW / 4, -9, 1).fill(0xe0b34c);
    if (palette.lit) {
      g.circle(-doorW / 2 - 4, -21, 1.8).fill(0xffd98a, 0.95);
      g.circle(-doorW / 2 - 4, -21, 6).fill(0xffd98a, 0.12);
      g.ellipse(-doorW / 2 - 4, -2, 8, 2).fill(0xffc861, 0.13);
    }

    // kind-specific facade
    if (building.kind === 'workshop') {
      g.rect(left + w * 0.74, roofTop - roofHeight * 0.55, w * 0.12, roofHeight * 0.75).fill(0x5b4a3a);
      g.rect(left + w * 0.72, roofTop - roofHeight * 0.62, w * 0.16, 4).fill(0x483a2d);
      g.circle(left + w * 0.2, -h * 0.45, Math.max(3, w * 0.06)).fill(0x8a8f99);
      g.circle(left + w * 0.2, -h * 0.45, Math.max(2, w * 0.04)).fill(0x3a3f47);
    } else if (building.kind === 'shop') {
      const awningW = w * 0.86;
      const ax = left + (w - awningW) / 2;
      const ay = -h * 0.55;
      for (let i = 0; i < 5; i += 1) {
        g.rect(ax + (awningW / 5) * i, ay, awningW / 5, 7).fill(i % 2 === 0 ? 0xd9d2c2 : 0xb64f45);
      }
      g.rect(ax, ay + 7, awningW, 2).fill(0x7a3a33);
    } else if (building.kind === 'arcade') {
      const signW = w * 0.5;
      g.roundRect(-signW / 2, roofTop + roofHeight * 0.55, signW, 9, 3).fill(0x2b2350);
      g.roundRect(-signW / 2 + 2, roofTop + roofHeight * 0.55 + 2, signW - 4, 5, 2).fill(0x7bd6ff, 0.9);
      g.circle(0, -h * 0.5, Math.max(4, w * 0.07)).fill(0xff7ad9, 0.85);
    }

    // milestone ornaments
    if (milestones.flag) {
      const fx = left + w * 0.3;
      const fy = roofTop - 2;
      g.rect(fx, fy - 15, 1.3, 15).fill(0x2a2a26, 0.9);
      g.poly([fx + 1.3, fy - 15, fx + 9, fy - 11.5, fx + 1.3, fy - 8]).fill(0xe0614e);
    }
    if (milestones.banner) {
      const bx = left + 4;
      const bw = w * 0.28;
      g.rect(bx, -h * 0.63, bw, 9).fill(lang.roof, 0.95);
      g.rect(bx + 2, -h * 0.63 + 2.5, bw - 4, 4).fill(0xe0b34c, 0.9);
    }
    if (milestones.beacon) {
      const by = tier === 4 ? roofTop - 24 : roofTop - 6;
      if (palette.lit) {
        g.circle(0, by, 13).fill(0xffd66b, 0.14);
      }
      g.circle(0, by, 3.2).fill(0xfff0b8, 0.95);
    }

    // level pips and name plate stay out of the way in appreciation mode
    if (!this.appreciation) {
      const pips = Math.min(level, 10);
      for (let i = 0; i < pips; i += 1) {
        g.rect(left + 3 + i * 4, -3, 2.4, 2.4).fill(0xf0d27a, 0.9);
      }
      g.roundRect(-17, 25, 34, 14, 6).fill(0x14170f, 0.62);
    }

    node.addChild(g);

    const label = new Text({
      text: truncate(building.name, 14),
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: 12,
        fontWeight: '700',
        fill: 0xf2ecdc,
        stroke: { color: 0x14170f, width: 2.5 },
      },
    });
    label.anchor.set(0.5, 0);
    label.y = 6;
    label.visible = !this.appreciation;
    const namePlate = new Graphics();
    namePlate
      .roundRect(-label.width / 2 - 6, label.y - 2, label.width + 12, label.height + 4, 5)
      .fill({ color: 0x14170f, alpha: 0.55 });
    namePlate.visible = !this.appreciation;
    node.addChild(namePlate, label);

    const tierColor: Record<HouseTier, number> = { 1: 0xd8cbb2, 2: 0xe0b34c, 3: 0x9fd8ff, 4: 0xffd66b };
    const levelText = new Text({
      text: `Lv.${building.level}`,
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: 10,
        fontWeight: '700',
        fill: tierColor[tier],
        stroke: { color: 0x14170f, width: 2.5 },
      },
    });
    levelText.anchor.set(0.5, 0);
    levelText.y = 27;
    levelText.visible = !this.appreciation;
    node.addChild(levelText);
    return node;
  }

  private spawnVillagers(building: Building, cx: number, baseY: number, node: Container): void {
    if (building.level <= 0) return;
    const count = Math.min(building.level, 3);
    const crowdJobs = ['artisan', 'scholar', 'explorer'] as const;
    const crowdNames = ['Aki', 'Bram', 'Cleo', 'Dora', 'Emil', 'Faye', 'Goro', 'Hana', 'Ivo', 'Juno', 'Kai', 'Lena'];
    for (let i = 0; i < count; i += 1) {
      const seed = building.repositoryId + i * 97;
      const look = villagerLook({
        id: seed,
        name: `${building.name}-${crowdNames[Math.abs(seed) % crowdNames.length]}`,
        job: crowdJobs[Math.abs(seed) % crowdJobs.length],
        level: 1,
      });
      const art = this.drawVillagerArt(look, 1, false, false);
      art.body.scale.set(0.8 * look.height, 0.8 * look.height);
      const node = new Container();
      node.addChild(art.body);
      const homeX = cx + (i - (count - 1) / 2) * 14;
      node.x = homeX;
      node.y = baseY - 4;
      this.villagerLayer.addChild(node);
      this.villagers.push({
        node,
        homeX,
        baseY: baseY - 4,
        phase: Math.random() * Math.PI * 2,
        speed: 0.35 + Math.random() * 0.3,
        range: 10 + Math.random() * 8,
      });
    }
    void node;
  }

  private syncRareVillagers(): void {
    if (!this.state) return;
    const unlocked = this.state.rare.filter((villager) => villager.unlockedAt !== null);
    const alive = new Set(unlocked.map((villager) => villager.id));
    for (const [id, sprite] of this.rareSprites) {
      if (alive.has(id)) continue;
      sprite.node.destroy({ children: true });
      this.rareSprites.delete(id);
    }
    for (const villager of unlocked) {
      if (this.rareSprites.has(villager.id)) continue;
      this.rareSprites.set(villager.id, this.createRareSprite(villager));
    }
  }

  private createRareSprite(villager: RareVillager): RareSprite {
    const color = RARITY_COLORS[villager.rarity];
    const node = new Container();
    const g = new Graphics();
    g.ellipse(0, 1, 6, 2).fill({ color: 0x000000, alpha: 0.22 });
    g.moveTo(-4, -8)
      .quadraticCurveTo(0, -12, 4, -8)
      .lineTo(3, 0)
      .lineTo(-3, 0)
      .closePath()
      .fill(color);
    g.circle(0, -12, 3).fill(0xf0d2ae);
    if (villager.rarity === 'legendary') {
      g.star(0, -18, 4, 2, 4).fill(0xffe08a);
    } else if (villager.rarity === 'rare') {
      g.circle(0, -19, 1.4).fill(0xfff6d0);
    }
    const art = new Container();
    art.addChild(g);
    node.addChild(art);
    const label = new Text({
      text: villager.name,
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: 10,
        fontWeight: '700',
        fill: 0xf3ead8,
        stroke: { color: 0x14170f, width: 2.5 },
      },
    });
    label.anchor.set(0.5, 0);
    label.y = 3;
    label.visible = !this.appreciation;
    const plate = new Graphics();
    plate
      .roundRect(-label.width / 2 - 5, 1, label.width + 10, label.height + 4, 4)
      .fill({ color: 0x14170f, alpha: 0.6 });
    plate.visible = !this.appreciation;
    node.addChild(plate, label);
    const x = 24 + Math.random() * Math.max(40, this.sceneWidth - 48);
    node.x = x;
    node.y = this.sceneHeight - 20;
    node.eventMode = 'static';
    node.cursor = 'pointer';
    node.hitArea = new Rectangle(-14, -26, 28, 44);
    node.on('pointertap', () => this.callbacks.onRare(villager));
    this.rareLayer.addChild(node);
    return {
      node,
      art,
      baseY: this.sceneHeight - 20,
      x,
      dir: Math.random() > 0.5 ? 1 : -1,
      speed: 9 + Math.random() * 8,
      phase: Math.random() * Math.PI * 2,
    };
  }

  private drawOverlay(width: number, height: number): void {
    const palette = PALETTES[this.phase];
    this.overlay.clear();
    if (palette.lit) {
      this.overlay.rect(0, 0, width, height).fill(0x0a1430, this.phase === 'night' ? 0.22 : 0.1);
    } else {
      this.overlay.rect(0, 0, width, height).fill(0xffe8b0, 0.02);
    }
  }

  /** Draws the single active village event (at most one) near the first plot. */
  private syncEventSprite(): void {
    const event = this.state?.randomEvents?.[0] ?? null;
    const signature = event ? `${event.id}:${event.kind}` : '';
    if (signature === this.eventSignature) return;
    this.eventSignature = signature;
    this.eventSprite?.destroy({ children: true });
    this.eventSprite = null;
    if (!event) return;

    const node = new Container();
    const art = new Graphics();
    if (event.kind === 'merchant') {
      art.rect(-12, -15, 24, 9).fill(0x8a5a33);
      art.rect(-10, -22, 20, 7).fill(0xa9713f);
      art.circle(-8, -5, 3).fill(0x3b2a1c);
      art.circle(8, -5, 3).fill(0x3b2a1c);
      art.rect(-0.8, -36, 1.6, 14).fill(0x6b4a2f);
      art.ellipse(0, -37, 10, 3.6).fill(0xf2e0b8);
      art.ellipse(0, -37, 10, 3.6).stroke({ width: 1, color: 0xc9a06a });
      art.circle(-17, -9, 2.6).fill(0xf0c9a0);
      art.rect(-19.4, -6.6, 5, 8).fill(0x5b7fa6);
    } else if (event.kind === 'chest') {
      art.rect(-10, -11, 20, 10).fill(0x8a5a33);
      art.rect(-10, -16, 20, 5).fill(0xa9713f);
      art.rect(-1.2, -16, 2.4, 15).fill(0xffd66b);
      art.circle(0, -7, 2.2).fill(0xffe08a);
      art.circle(-7, -17, 1.2).fill(0xfff3c4, 0.9);
      art.circle(5, -19, 1).fill(0xfff3c4, 0.8);
    } else if (event.kind === 'traveler') {
      art.circle(0, -20, 3).fill(0xf0c9a0);
      art.rect(-3.4, -17, 6.8, 11).fill(0x6b8f4f);
      art.rect(-8, -15, 4.4, 7).fill(0x8a5a33);
      art.moveTo(-5, -16).lineTo(7, -1).stroke({ width: 1.6, color: 0x6b4a2f });
      art.rect(-3, -6, 2, 5).fill(0x4a3a2a);
      art.rect(1, -6, 2, 5).fill(0x4a3a2a);
    } else {
      art.moveTo(-14, -22).lineTo(14, -22).stroke({ width: 1, color: 0xd9c48a });
      art.circle(-10, -27, 4).fill(0xe25b4c);
      art.circle(10, -27, 4).fill(0xe25b4c);
      art.circle(-10, -27, 7).fill(0xffb4a1, 0.18);
      art.circle(10, -27, 7).fill(0xffb4a1, 0.18);
      art.rect(-8, -38, 16, 7).fill(0xf2d06b);
      art.rect(-8, -38, 16, 7).stroke({ width: 1, color: 0xb98f3e });
      art.rect(-1, -31, 2, 9).fill(0x8a5a33);
    }
    node.addChild(art);

    const label = new Text({
      text: `${event.label}  +${event.rewardGold}G`,
      style: {
        fontFamily: 'Segoe UI, Yu Gothic UI, sans-serif',
        fontSize: 10,
        fontWeight: '600',
        fill: this.phase === 'night' ? 0xfff3c4 : 0x3b2a1c,
        stroke: { color: this.phase === 'night' ? 0x1c2018 : 0xf6efdc, width: 3 },
      },
    });
    label.anchor.set(0.5);
    label.y = -46;
    label.visible = !this.appreciation;
    node.addChild(label);

    const x = (this.plotXs[0] ?? 40) + 92;
    this.eventBaseY = this.sceneHeight * 0.62 + 16;
    node.x = x;
    node.y = this.eventBaseY;
    node.scale.set(0.8);
    node.alpha = 0;
    this.eventLayer.addChild(node);
    this.eventSprite = node;
    this.actors.push({
      node,
      age: 0,
      duration: 0.45,
      persist: true,
      update: (age) => {
        const progress = Math.min(1, age / 0.45);
        node.alpha = progress;
        node.scale.set(0.8 + progress * 0.2);
      },
    });
  }
  private tick(deltaMs: number): void {
    if (!this.state) return;
    this.elapsed += deltaMs / 1000;
    for (const puff of this.puffs) {
      puff.life -= deltaMs / 1000;
      puff.node.x += puff.vx * (deltaMs / 1000);
      puff.node.y += puff.vy * (deltaMs / 1000);
      puff.node.alpha = Math.max(0, puff.life / 1.6);
    }
    for (let index = this.puffs.length - 1; index >= 0; index -= 1) {
      if (this.puffs[index].life <= 0) {
        this.puffs[index].node.destroy();
        this.puffs.splice(index, 1);
      }
    }
    for (const fog of this.fogNodes) {
      fog.node.alpha = 0.92 + Math.sin(this.elapsed * 0.6 + fog.phase) * 0.05;
    }
    if (this.seasonalSprite) {
      const pulse = 1 + Math.sin(this.elapsed * 2.2) * 0.06;
      this.seasonalSprite.scale.set(pulse);
      this.seasonalSprite.y = Math.round(this.sceneHeight * 0.5) + 2 + Math.sin(this.elapsed * 1.5) * 2;
    }
    if (this.eventSprite) {
      this.eventSprite.y = this.eventBaseY + Math.sin(this.elapsed * 2.4) * 1.6;
      this.eventSprite.scale.set(1 + Math.sin(this.elapsed * 1.8) * 0.02);
    }
    if (this.animations && this.weather === 'snow') {
      this.snowTimer += deltaMs / 1000;
      if (this.snowTimer > 0.3) {
        this.snowTimer = 0;
        this.spawnSnowflake();
      }
    }
    if (this.animations && this.weather === 'rain') {
      this.rainTimer += deltaMs / 1000;
      if (this.rainTimer > 0.05) {
        this.rainTimer = 0;
        this.spawnRainDrop();
      }
    }
    if (this.animations) {
      for (const mote of this.waterMotes) {
        mote.node.x = mote.baseX + Math.sin(this.elapsed * mote.speed + mote.phase) * mote.amp;
        mote.node.y = mote.baseY + Math.sin(this.elapsed * 0.8 + mote.phase) * 0.6;
        mote.node.alpha = 0.3 + 0.18 * Math.sin(this.elapsed * 0.9 + mote.phase * 1.7);
      }
      if (this.boat) this.boat.y = this.boatBaseY + Math.sin(this.elapsed * 0.9) * 1.1;
      const liveAgents = this.liveAgents;
      const fxAllowed = effectsAllowed(this.agents.length, this.lowPower, this.animations);
      const nowSec = Date.now() / 1000;
      for (const agent of this.agents) {
        const live = liveAgents.get(agent.id);
        if (live) {
          const completed = completionBurst(agent.status, live.status);
          if (fxAllowed && completed) this.spawnAgentBurst(agent);
          agent.status = live.status;
          agent.activity = live.activity ?? agent.activity;
          if (completed && this.chatterEnabled && Math.random() < 0.45) {
            this.say(agent, completionLine(live.job));
          }
        }
        const life = live ? agentLifeState(live, nowSec) : 'unknown';
        const working = life === 'working';
        const resting = life === 'resting';
        agent.working = working;
        agent.resting = resting;
        agent.mood = villagerMood(working ? 'working' : resting ? 'resting' : 'idle');
        agent.targetX = working ? agent.workX : resting ? agent.restX : agent.homeX;
        agent.node.alpha = life === 'unknown' || life === 'disconnected' ? 0.62 : 1;
        if (agent.laptop) agent.laptop.visible = working;
        // Walk toward the current activity spot without mirroring the name label.
        const delta = agent.targetX - agent.node.x;
        const step = Math.min(Math.abs(delta), 34 * (deltaMs / 1000));
        if (step > 0.01) {
          agent.node.x += Math.sign(delta) * step;
        } else {
          agent.node.x = agent.targetX;
        }
        const walking = Math.abs(delta) > 1;
        agent.baseY = agent.groundY - (resting ? 1 : 4);
        const bob = agent.resting ? 0.25 : agent.working ? 0.8 : 0.4;
        const talking = (this.talkUntil.get(agent.id) ?? 0) > this.elapsed;
        const hop = talking
          ? Math.abs(Math.sin(this.elapsed * 8 + agent.phase)) * 1.1
          : walking
            ? Math.abs(Math.sin(this.elapsed * 9 + agent.phase)) * 0.9
            : 0;
        agent.node.y = agent.baseY + Math.sin(this.elapsed * (agent.working ? 6 : 2) + agent.phase) * bob - hop;
        if (!fxAllowed) continue;
        const sparkEvery = sparkInterval(agent.mood, agent.activity);
        if (sparkEvery !== null && this.sparks.length < 120) {
          agent.sparkTimer -= deltaMs / 1000;
          if (agent.sparkTimer <= 0) {
            agent.sparkTimer += sparkEvery;
            this.spawnAgentSpark(agent);
          }
        }
        const ambientEvery = ambientInterval(agent.mood);
        if (ambientEvery !== null && this.actors.length < 12) {
          agent.ambientTimer -= deltaMs / 1000;
          if (agent.ambientTimer <= 0) {
            agent.ambientTimer += ambientEvery;
            this.spawnRestMark(agent);
          }
        }
      }
      this.tickChatter(deltaMs / 1000);
      this.tickLife(deltaMs / 1000);
      for (const sprite of this.rareSprites.values()) {
        sprite.x += sprite.dir * sprite.speed * (deltaMs / 1000);
        if (sprite.x < 16) {
          sprite.x = 16;
          sprite.dir = 1;
        } else if (sprite.x > this.sceneWidth - 16) {
          sprite.x = this.sceneWidth - 16;
          sprite.dir = -1;
        }
        sprite.node.x = sprite.x;
        sprite.node.y = sprite.baseY + Math.sin(this.elapsed * 2 + sprite.phase) * 1.2;
        sprite.art.scale.x = sprite.dir;
      }
      for (const villager of this.villagers) {
        const x = villager.homeX + Math.sin(this.elapsed * villager.speed + villager.phase) * villager.range;
        villager.node.x = x;
        villager.node.scale.x = Math.cos(this.elapsed * villager.speed + villager.phase) >= 0 ? 1 : -1;
        const stroll = Math.sin(this.elapsed * 0.45 + villager.phase);
        const pacing = Math.abs(stroll) < 0.22 ? 0 : 1;
        villager.node.y = villager.baseY + Math.abs(Math.sin(this.elapsed * 5 + villager.phase)) * -0.9 * pacing;
        villager.node.alpha = pacing === 0 ? 0.92 : 1;
      }
      for (let index = this.sparks.length - 1; index >= 0; index -= 1) {
        const spark = this.sparks[index];
        spark.life += deltaMs / 1000;
        const progress = spark.life / spark.maxLife;
        if (progress >= 1) {
          spark.node.destroy();
          this.sparks.splice(index, 1);
          continue;
        }
        spark.vy += (spark.gravity ?? 380) * (deltaMs / 1000);
        spark.node.x += spark.vx * (deltaMs / 1000);
        spark.node.y += spark.vy * (deltaMs / 1000);
        spark.node.rotation += spark.spin * (deltaMs / 1000);
        spark.node.alpha = 1 - progress * progress;
        spark.node.scale.set(1 - progress * 0.5);
      }
      for (let index = this.actors.length - 1; index >= 0; index -= 1) {
        const actor = this.actors[index];
        actor.age += deltaMs / 1000;
        actor.update(actor.age);
        if (actor.age >= actor.duration) {
          if (!actor.persist) actor.node.destroy({ children: true });
          this.actors.splice(index, 1);
        }
      }
    }
    if (!this.animations) {
      this.app?.ticker.stop();
      this.app?.render();
    }
  }

  /** Stops simulation while the window is hidden or tucked away in the tray. */
  setSuspended(suspended: boolean): void {
    this.suspended = suspended;
    this.applyTickerState();
  }

  private applyTickerState(): void {
    if (!this.app) return;
    const visible = !document.hidden && !this.suspended;
    if (visible && (this.animations || this.lowPower)) {
      this.app.ticker.start();
      this.app.ticker.maxFPS = this.lowPower ? 15 : 30;
    } else {
      this.app.ticker.stop();
      this.app.render();
    }
  }

  private attachInput(): void {
    const canvas = this.canvas;
    this.visibilityHandler = () => this.applyTickerState();
    canvas.addEventListener('pointerdown', (event) => {
      this.dragging = true;
      this.dragMoved = false;
      this.dragStartX = event.clientX;
      this.dragStartScroll = this.scrollX;
    });
    canvas.addEventListener('pointermove', (event) => {
      this.lastPointer.x = event.clientX;
      this.lastPointer.y = event.clientY;
      if (this.drag) {
        this.updateDrag(event.clientX);
        return;
      }
      if (!this.dragging) return;
      const delta = event.clientX - this.dragStartX;
      if (Math.abs(delta) > 4) this.dragMoved = true;
      this.setScroll(this.dragStartScroll - delta);
    });
    const end = () => {
      this.endDrag();
      if (this.dragMoved) {
        this.suppressClick = true;
        setTimeout(() => (this.suppressClick = false), 60);
      }
      this.dragging = false;
      this.dragMoved = false;
    };
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointerleave', end);
    canvas.addEventListener('wheel', (event) => {
      event.preventDefault();
      this.setScroll(this.scrollX + (event.deltaX || event.deltaY));
    }, { passive: false });
  }

  private lastPointer = { x: 0, y: 0 };


  /** Scrolls to a repository's house and plays a locator pulse. */
  focus(repositoryId: number): void {
    const house = this.houses.find((entry) => entry.building.repositoryId === repositoryId);
    if (!house) return;
    this.setScroll(house.x - this.sceneWidth / 2 + house.width / 2);
    const ring = new Graphics();
    ring.x = house.x;
    ring.y = house.node.y - house.width * 0.2;
    this.fxLayer.addChild(ring);
    this.addActor(ring, 1.8, (age) => {
      ring.clear();
      const t = (age % 0.9) / 0.9;
      ring
        .circle(0, 0, 18 + t * 46)
        .stroke({ width: 2, color: 0xffe4a3, alpha: 0.85 * (1 - t) });
    });
  }

  private setScroll(value: number): void {
    this.scrollX = Math.max(0, Math.min(value, this.maxScroll));
    this.stageRoot.x = -this.scrollX;
    if (!this.animations) this.app?.render();
  }

  private clampScroll(): void {
    this.scrollX = Math.max(0, Math.min(this.scrollX, this.maxScroll));
    this.stageRoot.x = -this.scrollX;
  }
}














