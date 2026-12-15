import type { AgentJob } from "./types";

export type VillagerHairStyle =
  | "short"
  | "long"
  | "bun"
  | "spiky"
  | "ponytail"
  | "bald";

export type VillagerHat = "none" | "bandana" | "cap" | "scholar" | "explorer";

export type VillagerAccessory = "none" | "glasses" | "scarf" | "apron" | "satchel";

/** Cosmetic look derived from a villager's identity and profession. */
export interface VillagerLook {
  skin: number;
  hair: number;
  hairStyle: VillagerHairStyle;
  coat: number;
  accent: number;
  legs: number;
  hat: VillagerHat;
  accessory: VillagerAccessory;
  /** Vertical body scale, 0.94..1.08. */
  height: number;
}

const SKINS = [0xf7dcc0, 0xf1cfa4, 0xe3b383, 0xc68a5e, 0x9a6844, 0x7a4e33];
const HAIRS = [0x2c221b, 0x4a3120, 0x6b4423, 0xa26b35, 0xd9b25f, 0x8a8f99, 0x8c3b2f, 0x3d5a80];
const HAIR_STYLES: VillagerHairStyle[] = [
  "short",
  "long",
  "bun",
  "spiky",
  "ponytail",
  "bald",
];
const COATS = [
  0x5b8def,
  0x7ad6a6,
  0xe0a24c,
  0xc56bd8,
  0xd96c5f,
  0x4fb0c6,
  0xe7c15a,
  0x9c8ae0,
  0x63b36b,
  0xcf7f9e,
  0x8f7b6c,
  0x4d6f9e,
];
const ACCENTS = [0xf2ead4, 0x2f3a4a, 0xd9c48a, 0x3e5c4a, 0x9a4f4f, 0x5d4a7a, 0xe8e8e8];
const LEGS = [0x2d2a24, 0x38435a, 0x4a3a2a, 0x3b3b46, 0x55606b];

function hashKey(text: string): number {
  let value = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    value ^= text.charCodeAt(index);
    value = Math.imul(value, 0x01000193);
  }
  return value >>> 0;
}

function mixer(seed: number): () => number {
  let state = seed || 0x9e3779b9;
  return () => {
    state ^= state << 13;
    state ^= state >>> 17;
    state ^= state << 5;
    return (state >>> 0) / 0x100000000;
  };
}

function pick<T>(items: readonly T[], random: () => number): T {
  return items[Math.min(items.length - 1, Math.floor(random() * items.length))];
}

function jobKey(job: AgentJob | string): AgentJob {
  if (job === "scholar" || job === "explorer") return job;
  return "artisan";
}

/**
 * Stable per-villager look. Different ids or names give different
 * combinations of skin, hair, coat, accent and build; the job adds a
 * recognizable hat, prop and glasses.
 */
export function villagerLook(input: {
  id: number;
  name: string;
  job: AgentJob | string;
  level: number;
}): VillagerLook {
  const random = mixer(hashKey(`${input.id}:${input.name}`));
  const skin = pick(SKINS, random);
  const hair = pick(HAIRS, random);
  const hairStyle = pick(HAIR_STYLES, random);
  const coat = pick(COATS, random);
  const accent = pick(ACCENTS, random);
  const legs = pick(LEGS, random);
  const height = 0.94 + random() * 0.14;
  const job = jobKey(input.job);
  let hat: VillagerHat;
  let accessory: VillagerAccessory;
  if (job === "scholar") {
    hat = "scholar";
    accessory = "glasses";
  } else if (job === "explorer") {
    hat = "explorer";
    accessory = random() < 0.55 ? "scarf" : "satchel";
  } else {
    hat = random() < 0.5 ? "bandana" : "cap";
    accessory = random() < 0.65 ? "apron" : "none";
  }
  return { skin, hair, hairStyle, coat, accent, legs, hat, accessory, height };
}
