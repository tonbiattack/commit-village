/**
 * Village chatter: short, authored lines that make the village feel inhabited.
 *
 * Everything here is flavour text. It never claims that two agents actually
 * talked to each other; the lines are picked from small pools and shown as
 * speech bubbles above the villagers.
 */
import type { AgentJob } from "./types";

export type Random = () => number;

export interface ChatterAgent {
  name: string;
  job: AgentJob | string;
  level: number;
  /** work / wait / rest / unknown, as reported by the adapter. */
  mood: string;
  tokensToday: number;
}

export interface ChatterScene {
  season: string;
  weather: string;
  /** morning / day / evening / night. */
  phase: string;
  specialization: string;
  /** Active random-event kind, or null when nothing is happening. */
  eventKind: string | null;
}

const WORK = [
  "あと少しで片づく",
  "ここ、直せそうだ",
  "いい手を思いついた",
  "集中、集中…",
  "テストが通った！",
  "もう少しで完成",
];

const WORK_BY_JOB: Record<string, string[]> = {
  artisan: ["この細工、いい感じだ", "金づちの音が心地いい", "看板を塗り直そう", "今日は3つ作った"],
  scholar: ["面白い本を見つけた", "この説は怪しいな", "あと1ページだけ…", "図書館に寄りたい"],
  explorer: ["地図の続きを描こう", "遠くに灯りが見える", "次の谷へ行きたい", "いい道を見つけた"],
};

const IDLE = [
  "ふう、ひと休み",
  "次は何をしよう",
  "お茶でも淹れようか",
  "いい風だ",
  "村も少し大きくなった",
  "だれか来ないかな",
  "腰が痛い…",
  "空を眺めるのもいい",
];

const REST = ["すやすや…", "夢の中でもコード…", "休むのも仕事のうち", "あったかい…", "もう少しだけ…"];

const VETERAN = ["この村も大きくなった", "昔はここに家はなかった", "若い者には負けないぞ", "次の世代に残したい"];
const SEASONED = ["そろそろ次の段階だ", "腕が上がってきた", "いい仕事ができるようになった"];

const BY_PHASE: Record<string, string[]> = {
  morning: ["おはよう、いい朝だ", "朝の空気は気持ちいい"],
  day: ["いい天気だね", "日なたはあったかい"],
  evening: ["夕焼けがきれいだ", "そろそろ灯りを点けるか"],
  night: ["星がよく見える", "夜は静かでいい", "明日も早いな"],
};

const BY_SEASON: Record<string, string[]> = {
  spring: ["花が咲いてきた", "春の風だ"],
  summer: ["夏の日差しだ", "木陰が恋しい"],
  autumn: ["実りの季節だ", "落ち葉がきれい"],
  winter: ["雪が降りそうだ", "手がかじかむ"],
};

const BY_WEATHER: Record<string, string[]> = {
  rain: ["雨だね", "雨の日は家で作業", "屋根の音がいい"],
  snow: ["雪だ！", "足跡がつくね"],
};

const BY_SPECIALIZATION: Record<string, string[]> = {
  industry: ["工房の音が響く", "いい道具ができた"],
  academy: ["塔に新しい本が届いた", "学びの塔は今日も静か"],
  commerce: ["市が賑わってきた", "いい商いができそう"],
  ai: ["未来塔が光ってる", "塔の仕組みは不思議だ"],
};

const BUSY_TOKENS = ["今日はよく考えた", "頭をたくさん使った"];

const EVENT_SOLO: Record<string, string[]> = {
  merchant: ["旅の商人が来てる", "何を売ってるんだろう", "いい買い物ができそう"],
  chest: ["宝箱が落ちてる！", "中身はなんだろう", "開けていいのかな"],
  traveler: ["旅の人が来た", "遠い話を聞きたい", "どこから来たんだろう"],
  festival: ["お祭りだ！", "屋台の匂いがする", "今夜は賑やかだ"],
};

type Pair = [string, string];

const PAIRS: Record<string, Pair[]> = {
  acquaintance: [
    ["おはよう", "おはよう、今日もいい天気だね"],
    ["調子はどう？", "ぼちぼちだよ"],
    ["この辺り、静かだね", "うん、作業がはかどる"],
    ["また後でね", "ああ、またね"],
    ["いい村になってきたね", "少しずつだけどね"],
  ],
  friends: [
    ["そのPR、見たよ", "助かったよ、ありがとう"],
    ["詰まってない？", "ちょっとね、一緒に見てくれる？"],
    ["休憩しない？", "いいね、少し歩こう"],
    ["今日の作業、進んだ？", "おかげさまでね"],
    ["このリポジトリ、にぎやかだ", "PRがよく来るからね"],
    ["いい道具ができたよ", "見せてくれよ"],
  ],
  close: [
    ["今日の詰まり、直った？", "ああ、君の助言のおかげだ"],
    ["コーヒー淹れようか", "頼むよ、砂糖は少なめで"],
    ["この村も大きくなったね", "君と一緒に建てたんだ"],
    ["無理してない？", "大丈夫、少し休むよ"],
    ["次の目標は何にしよう", "君が決めていいよ"],
    ["今日は早めに切り上げよう", "賛成、星でも見ようか"],
  ],
  neighbor: [
    ["いい天気だね", "ほんと、作業がはかどる"],
    ["お疲れさま", "そちらもね"],
    ["村がにぎやかになってきた", "人が増えたからね"],
    ["この辺り、風が気持ちいい", "いい場所だよね"],
  ],
};

const SAME_JOB: Record<string, Pair[]> = {
  artisan: [
    ["いい細工ができた", "今度教えてくれ"],
    ["金づちの音、響くね", "いい音だろ"],
  ],
  scholar: [
    ["面白い本を見つけた", "あとで貸してくれ"],
    ["この説、どう思う？", "一緒に調べよう"],
  ],
  explorer: [
    ["地図の続き、描けた？", "あと少しで完成だ"],
    ["遠くにいい道があった", "今度一緒に行こう"],
  ],
};

const EVENT_PAIRS: Record<string, Pair[]> = {
  merchant: [
    ["商人が来てるって", "掘り出し物があるかも"],
    ["何を売ってるんだろう", "見に行こうよ"],
  ],
  chest: [
    ["宝箱が落ちてた", "開けてみたいね"],
    ["中身はなんだろう", "見てみよう"],
  ],
  traveler: [["旅の人が来たよ", "遠い話を聞きたいね"]],
  festival: [
    ["お祭りだって", "屋台の匂いがする"],
    ["今夜は賑やかだね", "少し寄ってみよう"],
  ],
};

const WEATHER_PAIRS: Record<string, Pair[]> = {
  rain: [
    ["雨だね", "雨の日は家で作業がいい"],
    ["屋根の音がいいね", "落ち着くよ"],
  ],
  snow: [
    ["雪だ！", "足跡がつくね"],
    ["寒いね", "手がかじかむよ"],
  ],
};

const SEASON_PAIRS: Record<string, Pair[]> = {
  summer: [["暑いね", "木陰で休もう"]],
  winter: [["寒いね", "あたたかい所へ行こう"]],
};

const CELEBRATION = ["また一つ、強くなった", "この村で一番になりたい", "努力が実ったな", "次の段階へ進むぞ"];
const CELEBRATION_BY_JOB: Record<string, string[]> = {
  artisan: ["いい腕になった"],
  scholar: ["知識が増えた"],
  explorer: ["世界が広がった"],
};

const COMPLETION = ["できた！", "やっと通った", "いい仕事になった", "ふう、完成だ"];
const COMPLETION_BY_JOB: Record<string, string[]> = {
  artisan: ["いい細工ができた"],
  scholar: ["いい考えがまとまった"],
  explorer: ["いい道を見つけた"],
};

function pooled(pool: readonly string[], recent: Set<string>, rng: Random): string {
  const fresh = pool.filter((line) => !recent.has(line));
  const source = fresh.length > 0 ? fresh : pool;
  const line = source[Math.floor(rng() * source.length)] ?? source[0] ?? "";
  remember(recent, line);
  return line;
}

function remember(recent: Set<string>, line: string): void {
  if (!line) return;
  recent.add(line);
  if (recent.size > 24) {
    const oldest = recent.values().next().value;
    if (oldest !== undefined) recent.delete(oldest);
  }
}

function contextLines(scene: ChatterScene): string[] {
  const out: string[] = [];
  out.push(...(BY_WEATHER[scene.weather] ?? []));
  out.push(...(BY_SEASON[scene.season] ?? []));
  out.push(...(BY_PHASE[scene.phase] ?? []));
  out.push(...(BY_SPECIALIZATION[scene.specialization] ?? []));
  const event = scene.eventKind ? EVENT_SOLO[scene.eventKind] : undefined;
  if (event && event.length > 0) out.push(event[0]);
  return out;
}

/** A single murmur for one villager. */
export function soloLine(
  agent: ChatterAgent,
  scene: ChatterScene,
  recent: Set<string>,
  rng: Random = Math.random,
): string {
  const pool: string[] = [];
  if (agent.mood === "rest") {
    pool.push(...REST);
  } else if (agent.mood === "work") {
    pool.push(...WORK, ...(WORK_BY_JOB[agent.job] ?? []));
  } else {
    pool.push(...IDLE);
  }
  if (agent.level >= 10) pool.push(...VETERAN);
  else if (agent.level >= 5) pool.push(...SEASONED);
  if (agent.tokensToday >= 50_000) pool.push(...BUSY_TOKENS);
  pool.push(...contextLines(scene));
  return pooled(pool, recent, rng);
}

/** A two-line exchange; `a` speaks first. */
export function pairExchange(
  tier: string,
  a: ChatterAgent,
  b: ChatterAgent,
  scene: ChatterScene,
  recent: Set<string>,
  rng: Random = Math.random,
): { a: string; b: string } {
  const pools: Pair[][] = [PAIRS[tier] ?? PAIRS.acquaintance];
  if (a.job === b.job && SAME_JOB[a.job]) pools.push(SAME_JOB[a.job]);
  if (scene.eventKind && EVENT_PAIRS[scene.eventKind]) pools.push(EVENT_PAIRS[scene.eventKind]);
  if (WEATHER_PAIRS[scene.weather]) pools.push(WEATHER_PAIRS[scene.weather]);
  if (SEASON_PAIRS[scene.season]) pools.push(SEASON_PAIRS[scene.season]);
  const all = pools.flat();
  const fresh = all.filter(([first, second]) => !recent.has(first) && !recent.has(second));
  const source = fresh.length > 0 ? fresh : all;
  const pair = source[Math.floor(rng() * source.length)] ?? PAIRS.acquaintance[0];
  remember(recent, pair[0]);
  remember(recent, pair[1]);
  return { a: pair[0], b: pair[1] };
}

/** A one-off line about the visitor currently in the village. */
export function eventLine(kind: string, recent: Set<string>, rng: Random = Math.random): string {
  const pool = EVENT_SOLO[kind];
  if (!pool) return "";
  return pooled(pool, recent, rng);
}

/** A proud line when a villager levels up. */
export function celebrationLine(job: string, rng: Random = Math.random): string {
  const pool = [...CELEBRATION, ...(CELEBRATION_BY_JOB[job] ?? [])];
  return pool[Math.floor(rng() * pool.length)] ?? CELEBRATION[0];
}

/** A short line when a working villager finishes. */
export function completionLine(job: string, rng: Random = Math.random): string {
  const pool = [...COMPLETION, ...(COMPLETION_BY_JOB[job] ?? [])];
  return pool[Math.floor(rng() * pool.length)] ?? COMPLETION[0];
}

/**
 * Seconds until the next bubble. Low power keeps the village quiet so the
 * app stays cheap on battery.
 */
export function chatterDelay(agentCount: number, lowPower: boolean, rng: Random = Math.random): number {
  if (agentCount <= 0) return 60;
  return lowPower ? 30 + rng() * 18 : 10 + rng() * 8;
}

/** How many bubbles may be on screen at once. */
export function maxChatterBubbles(lowPower: boolean): number {
  return lowPower ? 1 : 3;
}

/** How long a bubble stays up. Longer lines get a little more time. */
export function bubbleDuration(text: string): number {
  const characters = Array.from(text).length;
  return 2.8 + Math.min(2, characters * 0.09);
}

const GREETINGS = [
  "やあ",
  "こんにちは",
  "調子はどう？",
  "今日もいい日だね",
  "おつかれさま",
  "ちょっと一息つこうか",
];

const GREETINGS_BY_JOB: Record<string, string[]> = {
  artisan: ["手を止めて一息つこう", "この村の看板はまかせて"],
  scholar: ["ちょうどいい本を見つけたんだ", "少し話していかないか"],
  explorer: ["この先にいい眺めがあったよ", "足休めにちょうどいいね"],
};

const GREETINGS_BY_PHASE: Record<string, string[]> = {
  night: ["夜風が気持ちいいね", "夜更かしはほどほどに"],
  dawn: ["おはよう、朝の空気がいいね"],
  day: ["いい天気だね", "日なたはあたたかいね"],
  dusk: ["夕焼けがきれいだね", "そろそろ灯りをともそうか"],
};

/** A friendly line when the user clicks a villager. */
export function greetingLine(job: string, phase: string, rng: Random = Math.random): string {
  const pools: string[][] = [GREETINGS];
  if (GREETINGS_BY_JOB[job]) pools.push(GREETINGS_BY_JOB[job]);
  if (GREETINGS_BY_PHASE[phase]) pools.push(GREETINGS_BY_PHASE[phase]);
  const pool = pools[Math.floor(rng() * pools.length)] ?? GREETINGS;
  return pool[Math.floor(rng() * pool.length)] ?? GREETINGS[0];
}
