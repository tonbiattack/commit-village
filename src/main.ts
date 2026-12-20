import "./styles.css";

import * as api from "./api";
import { pickNewActivity } from "./activity";
import { commitsToNext, stageFor } from "./stage";
import { formatGold, formatRate, relativeTime } from "./format";
import { frameState } from "./history";
import { Panel } from "./panels";
import { postcardText, shareCaption, type ShareSummary } from "./share";
import { Sfx } from "./sound";
import type { Building, Snapshot, SyncReport, VillageState } from "./types";
import { VillageRenderer } from "./village";

const $ = <T extends HTMLElement>(selector: string): T => {
  const node = document.querySelector<T>(selector);
  if (!node) throw new Error(`missing element: ${selector}`);
  return node;
};

const scene = $<HTMLDivElement>("#scene");
const canvas = $<HTMLCanvasElement>("#village");
const gold = $<HTMLElement>("#stat-gold");
const rate = $<HTMLElement>("#stat-rate");
const today = $<HTMLElement>("#stat-today");
const buildings = $<HTMLElement>("#stat-buildings");
const syncStatus = $<HTMLElement>("#sync-status");
const syncButton = $<HTMLButtonElement>("#btn-sync");
const hoverTip = $<HTMLElement>("#hover-tip");
const toast = $<HTMLElement>("#toast");
const quest = $<HTMLElement>("#quest");
const newRepos = $<HTMLButtonElement>("#new-repos");
const eventPill = $<HTMLButtonElement>("#event-pill");
let eventExpiresAt = 0;
const stageChip = $<HTMLElement>("#stage");
const renownChip = $<HTMLElement>("#renown");
const timelapseLabel = $<HTMLElement>("#timelapse-label");

let state: VillageState | null = null;
let rendererReady = false;
let toastTimer = 0;
let currentHover: Building | null = null;
let previousLevels = new Map<number, number>();
let knownAchievements = new Set<string>();
let seenActivity: Set<string> | null = null;
let firstState = true;
const sfx = new Sfx();

function showToast(message: string, kind: "ok" | "error" = "ok"): void {
  toast.textContent = message;
  toast.dataset.kind = kind;
  toast.hidden = false;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.hidden = true;
  }, kind === "error" ? 7000 : 3500);
}

function setSyncBusy(busy: boolean): void {
  syncButton.disabled = busy;
  syncButton.textContent = busy ? "同期中…" : "同期";
  syncStatus.textContent = busy ? "同期しています" : state?.sync.lastError ? "同期エラー" : "待機中";
  syncStatus.dataset.kind = busy ? "busy" : state?.sync.lastError ? "error" : "idle";
}

function celebrateChanges(next: VillageState): void {
  // The first render establishes the baseline; only later changes are celebrated.
  if (firstState) {
    firstState = false;
    for (const building of next.buildings) previousLevels.set(building.repositoryId, building.level);
    for (const achievement of next.achievements) knownAchievements.add(achievement.id);
    return;
  }
  const grown: Building[] = [];
  for (const building of next.buildings) {
    const before = previousLevels.get(building.repositoryId);
    if (before !== undefined && building.level > before) grown.push(building);
    previousLevels.set(building.repositoryId, building.level);
  }
  if (grown.length > 0) {
    for (const building of grown.slice(0, 2)) {
      if (rendererReady) renderer.celebrate(building.repositoryId);
    }
    sfx.play("levelUp");
    const first = grown[0];
    showToast(
      grown.length === 1
        ? `${first.name} が Lv.${first.level} に育ちました`
        : `${grown.length} 件の建物がレベルアップしました`,
    );
  }

  const unlocked = next.achievements.filter(
    (achievement) => achievement.unlocked && !knownAchievements.has(achievement.id),
  );
  for (const achievement of next.achievements) knownAchievements.add(achievement.id);
  if (unlocked.length > 0) {
    sfx.play("unlock");
    if (rendererReady && next.buildings[0]) {
      renderer.celebrate(next.buildings[0].repositoryId, true);
    }
    const names = unlocked.map((achievement) => achievement.name).join("・");
    showToast(`実績解除「${names}」`);
  }
}

/**
 * Animates activity that arrived since the previous state. The first state
 * only records a baseline, and old or excessive events are skipped, so a
 * first sync or a long absence never floods the village with effects.
 */
function playActivityEvents(next: VillageState): void {
  const picked = pickNewActivity(next.recentEvents ?? [], seenActivity, next.generatedAt);
  seenActivity = picked.seen;
  if (!rendererReady) return;
  for (const batch of picked.batches) renderer.playActivity(batch.latest, batch.count);
  if (picked.batches.some((batch) => batch.kind === "release" || batch.kind === "pr_merge")) {
    sfx.play("unlock");
  }
}

let questKey = "";
let eventPillKey = "";

function updateHud(next: VillageState): void {
  state = next;
  sfx.setEnabled(next.settings.sound);
  const appreciation = next.settings.appreciation;
  document.body.classList.toggle("appreciation", appreciation);
  if (!appreciation) document.body.classList.remove("hud-peek");
  const stripHeight = Math.min(480, Math.max(160, next.settings.windowHeight));
  document.documentElement.style.setProperty("--strip-height", `${stripHeight}px`);
  const goldText = formatGold(next.wallet.gold);
  if (gold.textContent !== goldText) gold.textContent = goldText;
  const goldTitle =
    next.wallet.incomeBonusPercent > 0
      ? `装飾ボーナス +${next.wallet.incomeBonusPercent}% を含みます`
      : "コントリビューションで貯まるゴールド";
  if (gold.title !== goldTitle) gold.title = goldTitle;
  const rateText = formatRate(next.wallet.perHour);
  if (rate.textContent !== rateText) rate.textContent = rateText;
  const todayText = String(next.stats.today);
  if (today.textContent !== todayText) today.textContent = todayText;
  const buildingText = String(next.buildings.length);
  if (buildings.textContent !== buildingText) buildings.textContent = buildingText;

  const progress = stageFor(next.totals.commitsSeen);
  const remaining = commitsToNext(next.totals.commitsSeen);
  const stageText = `棟 / ${progress.stage.label}`;
  if (stageChip.textContent !== stageText) stageChip.textContent = stageText;
  stageChip.title =
    remaining !== null && progress.next
      ? `${progress.next.label}まで あと ${formatGold(remaining)} コミット`
      : "最高段階に到達しました。名声を重ねられます";
  const bonus = Math.round((next.prestige.multiplier - 1) * 100);
  renownChip.hidden = next.prestige.renown <= 0;
  renownChip.textContent = `名声 +${bonus}%`;
  renownChip.title = `転生 ${next.prestige.count} 回・名声 ${next.prestige.renown}`;

  const goal = next.buildings
    .filter((building) => building.toNextLevel > 0)
    .sort((a, b) => a.toNextLevel - b.toNextLevel)[0];
  if (goal) {
    quest.hidden = false;
    const key = `${goal.repositoryId}:${goal.toNextLevel}:${goal.name}`;
    if (key !== questKey) {
      questKey = key;
      quest.replaceChildren();
      const label = document.createElement("span");
      label.textContent = "つぎのレベルまで";
      const amount = document.createElement("strong");
      amount.textContent = `${formatGold(goal.toNextLevel)} コミット`;
      const name = document.createElement("span");
      name.className = "quest-name";
      name.textContent = goal.name;
      quest.append(label, amount, name);
    }
  } else {
    quest.hidden = true;
    questKey = "";
  }

  if (next.newRepositories.length > 0) {
    newRepos.hidden = false;
    newRepos.textContent = `+${next.newRepositories.length} 新しいリポジトリ`;
    newRepos.title = next.newRepositories.map((repo) => repo.fullName).join("\n");
  } else {
    newRepos.hidden = true;
  }

  celebrateChanges(next);
  playActivityEvents(next);
  updateEventPill(next);

  if (!next.sync.running) {
    if (next.sync.lastError) {
      syncStatus.textContent = "同期エラー";
      syncStatus.dataset.kind = "error";
      syncStatus.title = next.sync.lastError;
    } else if (next.sync.lastSuccessAt) {
      syncStatus.textContent = `同期 ${relativeTime(next.sync.lastSuccessAt)}`;
      syncStatus.dataset.kind = "idle";
      syncStatus.title = "";
    } else {
      syncStatus.textContent = next.demo ? "デモ" : "未同期";
      syncStatus.dataset.kind = "idle";
    }
  }
}


function span(className: string, text: string): HTMLSpanElement {
  const node = document.createElement("span");
  node.className = className;
  node.textContent = text;
  return node;
}

function clockText(expiresAt: number): string {
  const left = Math.max(0, Math.ceil((expiresAt * 1000 - Date.now()) / 1000));
  return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
}

/**
 * A single small pill for the currently active village event. Clicking it
 * claims the reward; the event disappears on its own when the timer runs out,
 * so ignoring it is always safe.
 */
function updateEventPill(next: VillageState): void {
  const event = next.randomEvents?.[0];
  if (!event) {
    eventPill.hidden = true;
    eventExpiresAt = 0;
    eventPillKey = "";
    return;
  }
  const icons: Record<string, string> = { merchant: "🛒", chest: "🎁", traveler: "🧳", festival: "🏮" };
  eventExpiresAt = event.expiresAt;
  eventPill.hidden = false;
  eventPill.dataset.kind = event.kind;
  eventPill.title = `${event.message}\n受け取ると +${formatGold(event.rewardGold)} G`;
  const key = `${event.id}:${event.label}:${event.rewardGold}`;
  const clock = eventPill.querySelector<HTMLElement>(".event-clock");
  if (key !== eventPillKey || !clock) {
    eventPillKey = key;
    eventPill.replaceChildren(
      span("event-icon", icons[event.kind] ?? "✨"),
      span("event-label", event.label),
      span("event-gain", `+${formatGold(event.rewardGold)} G`),
      span("event-clock", clockText(event.expiresAt)),
    );
    eventPill.classList.remove("pulse");
    // Restart the attention pulse only when a new event arrives.
    void eventPill.offsetWidth;
    eventPill.classList.add("pulse");
  } else {
    clock.textContent = clockText(event.expiresAt);
  }
}

async function claimEvent(): Promise<void> {
  const event = state?.randomEvents?.[0];
  if (!event || eventPill.disabled) return;
  eventPill.disabled = true;
  try {
    const result = await api.claimEvent(event.id);
    if (result.gold > 0) {
      sfx.play("coin");
      showToast(`${result.label} +${formatGold(result.gold)} G`);
    } else if (result.expired) {
      showToast("できごとは終わっていました");
    }
    await refresh();
  } catch (error) {
    showToast(api.errorMessage(error), "error");
  } finally {
    eventPill.disabled = false;
  }
}
let refreshInFlight = false;
let refreshQueued = false;

function applyState(next: VillageState): void {
  updateHud(next);
  if (rendererReady) renderer.update(next);
  panel.applyState(next);
}

async function refresh(): Promise<void> {
  if (refreshInFlight) {
    refreshQueued = true;
    return;
  }
  refreshInFlight = true;
  try {
    do {
      refreshQueued = false;
      const next = await api.getState();
      applyState(next);
    } while (refreshQueued);
  } catch (error) {
    showToast(api.errorMessage(error), "error");
  } finally {
    refreshInFlight = false;
  }
}

async function sync(): Promise<void> {
  if (!state || syncButton.disabled) return;
  setSyncBusy(true);
  try {
    const report: SyncReport = await api.syncNow();
    if (report.errors.length === 0 && report.gold > 0) {
      sfx.play("coin");
      showToast(`同期完了 +${formatGold(report.gold)} G（${report.commitsRewarded} コミット）`);
    } else {
      const summary =
        report.errors.length > 0
          ? `同期完了: ${report.commitsRewarded} コミット / ${report.errors.length} 件の警告`
          : `最新の状態です（${report.commitsRewarded} コミット）`;
      showToast(summary, report.errors.length > 0 ? "error" : "ok");
    }
  } catch (error) {
    showToast(api.errorMessage(error), "error");
  } finally {
    setSyncBusy(false);
    await refresh();
  }
}

const renderer = new VillageRenderer(scene, canvas, {
  onSelect(building) {
    if (building) {
      sfx.play("click");
      void panel.open("building", building);
    } else panel.close();
  },
  onPlace(kind, refId, x) {
    void api
      .movePlacement(kind, refId, x)
      .then((next) => applyState(next))
      .catch((error) => showToast(api.errorMessage(error), "error"));
  },
  onCollectSeasonal() {
    void api
      .collectSeasonal()
      .then((next) => {
        applyState(next);
        sfx.play("coin");
        showToast(`${next.seasonal.label}の実りを集めました +60G`, "ok");
      })
      .catch((error) => showToast(api.errorMessage(error), "error"));
  },
  onRare(villager) {
    sfx.play("unlock");
    showToast(`${villager.name}（${villager.rarity}）が村に来てくれました`, "ok");
  },
  onHover(building, clientX, clientY) {
    currentHover = building;
    if (!building) {
      hoverTip.hidden = true;
      return;
    }
    hoverTip.replaceChildren();
    const name = document.createElement("strong");
    name.textContent = building.name;
    const level = document.createElement("span");
    level.textContent = `Lv ${building.level} · ${building.rewardedCommits} コミット`;
    hoverTip.append(name, level);
    hoverTip.hidden = false;
    const width = hoverTip.offsetWidth || 160;
    const left = Math.min(Math.max(8, clientX - width / 2), window.innerWidth - width - 8);
    hoverTip.style.left = `${left}px`;
    hoverTip.style.top = `${Math.max(8, clientY - hoverTip.offsetHeight - 14)}px`;
  },
});

if (import.meta.env.DEV) {
  const chip = document.createElement("div");
  chip.id = "perf-chip";
  chip.className = "perf-chip";
  chip.textContent = "fps --";
  document.body.append(chip);
  window.setInterval(() => {
    const fps = renderer.getFps();
    chip.textContent = `${fps.toFixed(0)} fps / ${(1000 / Math.max(1, fps)).toFixed(1)} ms`;
  }, 1000);
}

const panel = new Panel($("#panel"), $("#panel-title"), $("#panel-body"), {
  setOpen(open) {
    void api.setPanelOpen(open).catch(() => undefined);
    scene.classList.toggle("panel-open", open);
  },
  toast: showToast,
  refresh,
  applyState(next) {
    updateHud(next);
    if (rendererReady) renderer.update(next);
  },
  onFocusRepository(repositoryId) {
    if (rendererReady) renderer.focus(repositoryId);
    panel.close();
  },
});

// Tray left click: the backend reveals the window and asks for the panel.
void api.onEvent("open-panel", () => {
  void panel.open("stats");
});

let timelapseTimer = 0;
let timelapseFrames: Snapshot[] = [];
let timelapseIndex = 0;

function stopTimelapse(): void {
  if (timelapseTimer) {
    window.clearInterval(timelapseTimer);
    timelapseTimer = 0;
  }
  timelapseLabel.classList.add("hidden");
  if (state) {
    updateHud(state);
    if (rendererReady) renderer.update(state);
  }
}

async function playTimelapse(): Promise<void> {
  if (timelapseTimer) {
    stopTimelapse();
    return;
  }
  if (!state) return;
  try {
    const frames = await api.growthHistory(120);
    if (frames.length < 2) {
      showToast("履歴が1日分しかありません。明日また開くと動きます。");
      return;
    }
    timelapseFrames = frames;
    timelapseIndex = 0;
    timelapseLabel.classList.remove("hidden");
    const step = () => {
      const base = state;
      const frame = timelapseFrames[timelapseIndex];
      if (!base || !frame) {
        stopTimelapse();
        return;
      }
      const view = frameState(base, frame);
      timelapseLabel.textContent = `${frame.day} · ${view.buildings.length}棟 · ${formatGold(frame.gold)} G`;
      gold.textContent = formatGold(frame.gold);
      buildings.textContent = String(view.buildings.length);
      if (rendererReady) renderer.update(view);
      timelapseIndex += 1;
      if (timelapseIndex >= timelapseFrames.length) {
        window.clearInterval(timelapseTimer);
        timelapseTimer = 0;
        window.setTimeout(() => {
          if (!timelapseTimer) stopTimelapse();
        }, 1500);
      }
    };
    step();
    timelapseTimer = window.setInterval(step, 620);
  } catch (error) {
    showToast(api.errorMessage(error), "error");
  }
}

function shareSummary(): ShareSummary | null {
  if (!state) return null;
  return {
    login: state.account?.login ?? null,
    demo: state.demo,
    buildingCount: state.buildings.length,
    gold: state.wallet.gold,
    totalCommits: state.prestige.totalCommits,
    rareCount: state.rare.length,
    seasonLabel: state.seasonal?.label ?? "",
  };
}

async function saveVillageImage(): Promise<void> {
  if (!state) return;
  const summary = shareSummary();
  const canvas = renderer.snapshotCanvas();
  if (!summary || !canvas) {
    showToast("描画の準備ができていません", "error");
    return;
  }
  try {
    const dpr = window.devicePixelRatio || 1;
    const header = Math.round(118 * dpr);
    const out = document.createElement("canvas");
    out.width = canvas.width;
    out.height = canvas.height + header;
    const ctx = out.getContext("2d");
    if (!ctx) return;
    const text = postcardText(summary, new Date());
    ctx.fillStyle = "#0f1720";
    ctx.fillRect(0, 0, out.width, out.height);
    ctx.drawImage(canvas, 0, header);
    ctx.fillStyle = "#e0b34c";
    ctx.font = `700 ${Math.round(11 * dpr)}px "Segoe UI", "Yu Gothic UI", sans-serif`;
    ctx.fillText("COMMIT VILLAGE", 24 * dpr, 26 * dpr);
    ctx.fillStyle = "#f6f1e7";
    ctx.font = `600 ${Math.round(21 * dpr)}px "Segoe UI", "Yu Gothic UI", sans-serif`;
    ctx.fillText(text.title, 24 * dpr, 56 * dpr);
    ctx.fillStyle = "#9fb0c0";
    ctx.font = `${Math.round(13 * dpr)}px "Segoe UI", "Yu Gothic UI", sans-serif`;
    ctx.fillText(text.subtitle, 24 * dpr, 80 * dpr);
    ctx.font = `${Math.round(12 * dpr)}px "Segoe UI", "Yu Gothic UI", sans-serif`;
    ctx.fillText(text.facts, 24 * dpr, 102 * dpr);
    ctx.textAlign = "right";
    ctx.fillStyle = "#6f8395";
    ctx.font = `${Math.round(11 * dpr)}px "Segoe UI", "Yu Gothic UI", sans-serif`;
    ctx.fillText("github.com/tonbiattack/commit-village", out.width - 24 * dpr, 102 * dpr);
    ctx.fillStyle = "#e0b34c";
    ctx.fillRect(0, header - Math.round(2 * dpr), out.width, Math.round(2 * dpr));
    const path = await api.saveVillageImage(out.toDataURL("image/png"));
    showToast(`絵葉書を保存しました: ${path}`);
  } catch (error) {
    showToast(api.errorMessage(error), "error");
  }
}

async function copyCaption(): Promise<void> {
  const summary = shareSummary();
  if (!summary) return;
  const text = shareCaption(summary);
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
    } else {
      const area = document.createElement("textarea");
      area.value = text;
      area.style.position = "fixed";
      area.style.opacity = "0";
      document.body.appendChild(area);
      area.select();
      document.execCommand("copy");
      area.remove();
    }
    showToast("共有用の説明文をコピーしました");
  } catch (error) {
    showToast(`コピーできませんでした: ${api.errorMessage(error)}`, "error");
  }
}

async function boot(): Promise<void> {
  try {
    await Promise.race([
      renderer.init(),
      new Promise<never>((_, reject) => {
        window.setTimeout(() => reject(new Error("描画エンジンの初期化がタイムアウトしました")), 5000);
      }),
    ]);
    rendererReady = true;
  } catch (error) {
    console.error(error);
    showToast(`描画の初期化に失敗しました: ${api.errorMessage(error)}`, "error");
  }

  try {
    const next = await api.getState();
    const setup = await api.setupStatus();
    let startHidden = next.settings.startHidden;
    applyState(next);
    if (!setup.onboardingDone && !next.hasToken && !next.demo) {
      startHidden = false;
      await panel.open("settings");
    }

    const handlers: Array<[string, (payload: unknown) => void]> = [
      [
        "window-visibility",
        (payload) => {
          renderer.setSuspended(payload === false);
        },
      ],
      [
        "state-changed",
        () => {
          void refresh();
        },
      ],
      [
        "sync-started",
        () => {
          setSyncBusy(true);
        },
      ],
      [
        "sync-progress",
        (payload) => {
          if (typeof payload === "string") syncStatus.textContent = payload;
        },
      ],
      [
        "sync-finished",
        (payload) => {
          const report = payload as SyncReport | null;
          setSyncBusy(false);
          if (report && report.errors.length > 0) {
            showToast(`同期: ${report.errors.length} 件の警告`, "error");
          }
        },
      ],
      [
        "sync-failed",
        (payload) => {
          setSyncBusy(false);
          showToast(typeof payload === "string" ? payload : "同期に失敗しました", "error");
        },
      ],
    ];
    for (const [event, handler] of handlers) {
      await api.onEvent<unknown>(event, handler);
    }


    window.setInterval(() => {
      if (document.hidden) return;
      void refresh();
    }, 60_000);

    const bonus = await api.claimDailyBonus().catch(() => null);
    if (bonus && bonus.gold > 0) {
      sfx.play("daily");
      showToast(`${bonus.streak}日つづけて開きました +${formatGold(bonus.gold)} G`);
    }

    if (startHidden) {
      renderer.setSuspended(true);
      await api.hideWindow().catch(() => undefined);
    } else {
      await api.showWindow().catch(() => undefined);
    }
  } catch (error) {
    showToast(api.errorMessage(error), "error");
    console.error(error);
  }
}

syncButton.addEventListener("click", () => void sync());
$("#btn-stats").addEventListener("click", () => void panel.toggle("stats"));
$("#btn-settings").addEventListener("click", () => void panel.toggle("settings"));
newRepos.addEventListener("click", () => void panel.open("settings"));
eventPill.addEventListener("click", () => void claimEvent());
$("#btn-hide").addEventListener("click", () => {
  renderer.setSuspended(true);
  void api.hideWindow();
});
$("#panel-close").addEventListener("click", () => panel.close());
window.setInterval(() => {
  if (!eventExpiresAt) return;
  const clock = eventPill.querySelector(".event-clock");
  if (clock) clock.textContent = clockText(eventExpiresAt);
  if (eventExpiresAt - Math.floor(Date.now() / 1000) <= 0) {
    eventPill.hidden = true;
    eventExpiresAt = 0;
  }
}, 1000);

// Right-clicking the strip opens settings, matching common tray-strip apps.
scene.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  void panel.open("settings");
});

// Clicking empty ground closes a building panel.
scene.addEventListener("pointerleave", () => {
  currentHover = null;
  hoverTip.hidden = true;
  document.body.classList.remove("hud-peek");
});
scene.addEventListener("pointermove", (event) => {
  if (!state?.settings.appreciation) return;
  const target = event.target as HTMLElement | null;
  const nearTop = event.clientY <= 44 || Boolean(target?.closest("#hud"));
  document.body.classList.toggle("hud-peek", nearTop);
});
window.addEventListener("blur", () => {
  currentHover = null;
  hoverTip.hidden = true;
});
scene.addEventListener("pointerdown", (event) => {
  if ((event.target as HTMLElement).closest("#hud, #panel, .hover-tip")) return;
  if (!currentHover && panel.isOpen) panel.close();
});

window.addEventListener("keydown", (event) => {
  if (event.key === "Escape") panel.close();
});

window.addEventListener("cv:timelapse", () => void playTimelapse());
window.addEventListener("cv:save-image", () => void saveVillageImage());
window.addEventListener("cv:copy-caption", () => void copyCaption());

// Dragging the HUD handle moves the whole strip. We call startDragging
// explicitly instead of using data-tauri-drag-region so a double click does
// not maximize the window.
for (const handle of document.querySelectorAll<HTMLElement>("[data-drag-handle]")) {
  handle.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    if ((event.target as HTMLElement).closest("button, a, input, select, textarea, label")) return;
    event.preventDefault();
    void api.startDragging().catch(() => undefined);
  });
}

void boot();






