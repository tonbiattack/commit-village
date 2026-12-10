export function compactNumber(value: number): string {
  if (!Number.isFinite(value)) return '—';
  const n = Math.round(value);
  if (n < 1000) return String(n);
  if (n < 10_000) return `${trimZero(n / 1000)}k`;
  if (n < 100_000_000) return `${trimZero(n / 10_000)}万`;
  return `${trimZero(n / 100_000_000)}億`;
}

function trimZero(value: number): string {
  return value.toFixed(1).replace(/\.0$/, '');
}

/** Compact token counts: 950, 12.3k, 1.4M. */
export function formatTokens(value: number): string {
  const tokens = Math.max(0, Math.round(value));
  if (tokens < 1_000) return String(tokens);
  if (tokens < 1_000_000) {
    const thousands = tokens / 1_000;
    return `${thousands < 100 ? thousands.toFixed(1).replace(/\.0$/, '') : Math.round(thousands)}k`;
  }
  return `${(tokens / 1_000_000).toFixed(1).replace(/\.0$/, '')}M`;
}

export function formatGold(value: number): string {
  return compactNumber(value);
}

export function formatRate(perHour: number): string {
  return `${compactNumber(perHour)}/時`;
}

export function relativeTime(timestamp: number | null, now = Math.floor(Date.now() / 1000)): string {
  if (!timestamp) return 'まだ';
  const diff = Math.max(0, now - timestamp);
  if (diff < 60) return 'たった今';
  if (diff < 3600) return `${Math.floor(diff / 60)}分前`;
  if (diff < 86_400) return `${Math.floor(diff / 3600)}時間前`;
  if (diff < 86_400 * 30) return `${Math.floor(diff / 86_400)}日前`;
  return new Date(timestamp * 1000).toLocaleDateString('ja-JP', { month: 'short', day: 'numeric' });
}

/** Cumulative commit thresholds for levels 1..=6, mirroring `game.rs`. */
const LEVEL_THRESHOLDS = [1, 10, 30, 100, 300, 1000];

export function levelProgress(level: number, rewarded: number): number {
  if (level <= 0) return 0;
  const start = levelStart(level);
  const next = nextLevelAt(level);
  if (next <= start) return 1;
  return Math.min(1, Math.max(0, (rewarded - start) / (next - start)));
}

export function levelStart(level: number): number {
  return threshold(level);
}

export function nextLevelAt(level: number): number {
  return threshold(level + 1);
}

function threshold(level: number): number {
  if (level <= 0) return LEVEL_THRESHOLDS[0];
  if (level <= LEVEL_THRESHOLDS.length) return LEVEL_THRESHOLDS[level - 1];
  return Math.ceil(LEVEL_THRESHOLDS[LEVEL_THRESHOLDS.length - 1] * 1.5 ** (level - LEVEL_THRESHOLDS.length));
}

export type DayPhase = 'night' | 'dawn' | 'day' | 'dusk';

export function dayPhase(hour: number): DayPhase {
  if (hour < 5 || hour >= 21) return 'night';
  if (hour < 8) return 'dawn';
  if (hour < 17) return 'day';
  return 'dusk';
}

const LANGUAGE_KEYS: Record<string, string> = {
  typescript: 'typescript',
  javascript: 'javascript',
  python: 'python',
  go: 'go',
  rust: 'rust',
  java: 'java',
  'c#': 'csharp',
  'c++': 'cpp',
  c: 'c',
  ruby: 'ruby',
  php: 'php',
  swift: 'swift',
  kotlin: 'kotlin',
  shell: 'shell',
  html: 'html',
  css: 'css',
  vue: 'vue',
  svelte: 'svelte',
  dart: 'dart',
  lua: 'lua',
  elixir: 'elixir',
  haskell: 'haskell',
  scala: 'scala',
  zig: 'zig',
  'jupyter notebook': 'notebook',
  makefile: 'makefile',
  dockerfile: 'dockerfile',
};

export function languageKey(language: string | null): string {
  if (!language) return 'other';
  return LANGUAGE_KEYS[language.toLowerCase()] ?? 'other';
}

export function languageLabel(language: string | null): string {
  return language ?? '言語未設定';
}

export function truncate(value: string, max: number): string {
  if ([...value].length <= max) return value;
  return `${[...value].slice(0, Math.max(1, max - 1)).join('')}…`;
}

export function isoDate(timestamp: number | null): string {
  if (!timestamp) return '—';
  return new Date(timestamp * 1000).toLocaleString('ja-JP', {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}
