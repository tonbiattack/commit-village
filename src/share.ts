import { formatGold } from './format';
import { stageFor } from './stage';

export interface ShareSummary {
  login: string | null;
  demo: boolean;
  buildingCount: number;
  gold: number;
  totalCommits: number;
  rareCount: number;
  seasonLabel: string;
}

export interface PostcardText {
  title: string;
  subtitle: string;
  facts: string;
}

function who(summary: ShareSummary): string {
  if (summary.demo) return 'デモの村';
  return summary.login ? `@${summary.login} の村` : 'わたしの村';
}

/** One or two lines that can be pasted into a post next to the image. */
export function shareCaption(summary: ShareSummary): string {
  const stage = stageFor(summary.totalCommits).stage.label;
  const facts = [
    `建物 ${summary.buildingCount}棟`,
    `累計 ${summary.totalCommits.toLocaleString('ja-JP')}コミット`,
    `${formatGold(summary.gold)}G`,
  ];
  if (summary.rareCount > 0) facts.push(`レア村人 ${summary.rareCount}人`);
  if (summary.seasonLabel) facts.push(`季節は${summary.seasonLabel}`);
  return `${who(summary)}は「${stage}」まで育ちました。${facts.join('・')} #CommitVillage`;
}

/** Fixed-size text blocks drawn on the exported postcard header. */
export function postcardText(summary: ShareSummary, date: Date): PostcardText {
  const stage = stageFor(summary.totalCommits).stage.label;
  const day = `${date.getFullYear()}/${String(date.getMonth() + 1).padStart(2, '0')}/${String(
    date.getDate(),
  ).padStart(2, '0')}`;
  const subtitle = [stage, day, summary.seasonLabel].filter((part) => part.length > 0).join(' ・ ');
  const facts = [
    `建物 ${summary.buildingCount}棟`,
    `累計 ${summary.totalCommits.toLocaleString('ja-JP')}コミット`,
    `${formatGold(summary.gold)}G`,
  ];
  if (summary.rareCount > 0) facts.push(`レア村人 ${summary.rareCount}人`);
  return {
    title: `Commit Village — ${who(summary)}`,
    subtitle,
    facts: facts.join(' ・ '),
  };
}

/** Clipboard text for the account name, without the @ when missing. */
export function shareAuthor(summary: ShareSummary): string {
  if (summary.demo) return 'デモ';
  return summary.login ?? 'ローカル';
}
