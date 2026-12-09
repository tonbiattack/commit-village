import "./styles.css";

import * as api from "./api";
import { formatGold, formatRate, relativeTime } from "./format";
import { Panel } from "./panels";
import type { Building, SyncReport, VillageState } from "./types";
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

let state: VillageState | null = null;
let rendererReady = false;
let toastTimer = 0;
let currentHover: Building | null = null;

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

function updateHud(next: VillageState): void {
  state = next;
  gold.textContent = formatGold(next.wallet.gold);
  rate.textContent = formatRate(next.wallet.perHour);
  today.textContent = String(next.stats.today);
  buildings.textContent = String(next.buildings.length);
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

async function refresh(): Promise<void> {
  try {
    const next = await api.getState();
    updateHud(next);
    if (rendererReady) renderer.update(next);
    panel.applyState(next);
  } catch (error) {
    showToast(api.errorMessage(error), "error");
  }
}

async function sync(): Promise<void> {
  if (!state || syncButton.disabled) return;
  setSyncBusy(true);
  try {
    const report: SyncReport = await api.syncNow();
    const summary =
      report.errors.length > 0
        ? `同期完了: ${report.commitsRewarded} コミット / ${report.errors.length} 件の警告`
        : `同期完了: +${formatGold(report.gold)} G（${report.commitsRewarded} コミット）`;
    showToast(summary, report.errors.length > 0 ? "error" : "ok");
  } catch (error) {
    showToast(api.errorMessage(error), "error");
  } finally {
    setSyncBusy(false);
    await refresh();
  }
}

const renderer = new VillageRenderer(scene, canvas, {
  onSelect(building) {
    if (building) void panel.open("building", building);
    else panel.close();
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

const panel = new Panel($("#panel"), $("#panel-title"), $("#panel-body"), {
  setOpen(open) {
    void api.setPanelOpen(open).catch(() => undefined);
    scene.classList.toggle("panel-open", open);
  },
  toast: showToast,
  refresh,
});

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
    updateHud(next);
    if (rendererReady) renderer.update(next);
    if (!setup.onboardingDone && !next.hasToken && !next.demo) {
      await panel.open("settings");
    }

    const handlers: Array<[string, (payload: unknown) => void]> = [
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

    await api.showWindow().catch(() => undefined);
  } catch (error) {
    showToast(api.errorMessage(error), "error");
    console.error(error);
  }
}

syncButton.addEventListener("click", () => void sync());
$("#btn-stats").addEventListener("click", () => void panel.toggle("stats"));
$("#btn-settings").addEventListener("click", () => void panel.toggle("settings"));
$("#btn-hide").addEventListener("click", () => void api.hideWindow());
$("#panel-close").addEventListener("click", () => panel.close());

// Right-clicking the strip opens settings, matching common tray-strip apps.
scene.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  void panel.open("settings");
});

// Clicking empty ground closes a building panel.
scene.addEventListener("pointerleave", () => {
  currentHover = null;
  hoverTip.hidden = true;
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

void boot();


