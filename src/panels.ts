let toolPreview = "";

import * as api from "./api";
import { formatGold, formatRate, formatTokens, languageLabel, levelProgress, relativeTime } from "./format";
import {
  AGENT_JOBS,
  AGENT_STATUSES,
  agentJobIcon,
  agentJobLabel,
  agentStatusLabel,
  careerLabel,
  careerProgress,
} from "./agents";

function minutes(seconds: number): string {
  if (seconds >= 3600) return `${(seconds / 3600).toFixed(1)}h`;
  return `${Math.max(0, Math.round(seconds / 60))}m`;
}
import { KIND_OPTIONS, kindLabel } from "./kinds";
import { LANDMARKS } from "./landmarks";
import { sparkline } from "./history";
import { searchRepositories } from "./repoSearch";
import { panelSignature } from "./panelSignature";
import type {
  Achievement,
  AgentJob,
  Building,
  BuildingKind,
  Decoration,
  ExpeditionState,
  LocalGitRepo,
  RareVillager,
  RepoOption,
  Quest,
  SetupStatus,
  Story,
  PublicSettings,
  VillageState,
} from "./types";

export type PanelKind = "settings" | "stats" | "building";

export interface PanelHooks {
  /** Asks the shell to grow or shrink the window around the panel. */
  setOpen(open: boolean): void;
  /** Shows a transient message in the strip. */
  toast(message: string, kind?: "ok" | "error"): void;
  /** Called after data-changing actions so the strip and renderer refresh. */
  refresh(): Promise<void>;
  /** Applies a state returned by an action to the whole strip. */
  applyState(state: VillageState): void;
  /** Moves the village view to the house of the given repository. */
  onFocusRepository?(repositoryId: number): void;
}

type Child = Node | string | null | undefined;

const STORY_LABELS: Record<string, string> = {
  settle: "開拓",
  completion: "完成式",
  festival: "祭り",
  bugfix: "バグ退治",
};

/** City-wide policies shown in the settings sheet. Percentages match the backend. */
const SPECIALIZATIONS: { id: string; name: string; detail: string }[] = [
  { id: "none", name: "標準", detail: "補正なし。どこまでも素朴な村" },
  { id: "industry", name: "工業", detail: "ゴールド +15% / 経験 -10%" },
  { id: "academy", name: "学術", detail: "経験 +20% / ゴールド -10%" },
  { id: "commerce", name: "商業", detail: "装飾 -15% / ゴールド・経験 -5%" },
  { id: "ai", name: "AI未来都市", detail: "遠征 +25% / ゴールド -5%" },
];

const EXPEDITION_DESTINATIONS: Record<string, { name: string; hint: string }> = {
  forest: { name: "若草の森", hint: "1分・やさしい・木材" },
  ruins: { name: "忘れられた遺跡", hint: "1分20秒・ふつう・布" },
  cavern: { name: "晶洞の洞窟", hint: "1分40秒・危険・鉱石" },
};

const EXPEDITION_POLICIES: Record<string, { name: string; hint: string }> = {
  safe: { name: "安全", hint: "報酬80%・戦力+10" },
  standard: { name: "標準", hint: "報酬100%" },
  bold: { name: "強行", hint: "報酬140%・戦力-8" },
};

const EXPEDITION_GEAR: Record<string, { name: string; hint: string }> = {
  map: { name: "古地図", hint: "戦力+8・素材+1" },
  torch: { name: "松明", hint: "戦力+6" },
  medkit: { name: "薬箱", hint: "戦力+12・素材+1" },
};

const EXPEDITION_MATERIALS: Record<string, string> = {
  wood: "木材",
  cloth: "布",
  ore: "鉱石",
};

function expeditionGearLabel(id: string): string {
  return EXPEDITION_GEAR[id]?.name ?? id;
}

function storyRow(story: Story): HTMLElement {
  return h(
    "div",
    { class: "story-row", "data-kind": story.kind },
    h("span", { class: "story-kind" }, STORY_LABELS[story.kind] ?? "できごと"),
    h(
      "div",
      { class: "story-body" },
      h("strong", {}, story.title),
      story.repository ? h("span", { class: "story-repo" }, story.repository) : null,
      story.detail ? h("span", { class: "story-detail" }, story.detail) : null,
    ),
    h(
      "span",
      { class: "story-meta" },
      story.count > 1 ? `×${story.count}・` : "",
      relativeTime(story.lastAt),
    ),
  );
}

function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs: Record<string, string | boolean | number | undefined> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs)) {
    if (value === undefined || value === false) continue;
    if (key === "class") node.className = String(value);
    else if (key === "text") node.textContent = String(value);
    else if (key.startsWith("on") && typeof value === "string") {
      // Handled below through data attributes; inline handlers are not used.
      continue;
    } else node.setAttribute(key, value === true ? "" : String(value));
  }
  for (const child of children) {
    if (child === null || child === undefined) continue;
    node.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return node;
}

function button(label: string, onClick: () => void, className = "button"): HTMLButtonElement {
  const node = h("button", { type: "button", class: className }, label);
  node.addEventListener("click", () => onClick());
  return node;
}

function checkbox(
  label: string,
  checked: boolean,
  onChange: (checked: boolean) => void,
): HTMLLabelElement {
  const input = h("input", { type: "checkbox" });
  input.checked = checked;
  input.addEventListener("change", () => onChange(input.checked));
  return h("label", { class: "toggle" }, input, h("span", {}, label));
}

function field(label: string, control: HTMLElement, hint?: string): HTMLElement {
  return h(
    "div",
    { class: "field" },
    h("label", { class: "field-label" }, label),
    control,
    hint ? h("p", { class: "field-hint" }, hint) : null,
  );
}

function pct(value: number, max: number): number {
  if (max <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((value / max) * 100)));
}

export class Panel {
  private kind: PanelKind | null = null;
  private building: Building | null = null;
  private state: VillageState | null = null;
  private setup: SetupStatus | null = null;
  private repos: RepoOption[] | null = null;
  private scanResults: LocalGitRepo[] | null = null;
  private repoError: string | null = null;
  private includePrivate = false;
  private busy = false;
  private tokenInputVisible = false;
  /** 再描画で消えないよう、入力途中のトークンを保持する。 */
  private tokenDraft = "";
  /** 村に表示するリポジトリの検索語。 */
  private villageRepoQuery = "";
  /** Last panel signature rendered from applyState, to skip no-op repaints. */
  private signature = "";

  constructor(
    private readonly root: HTMLElement,
    private readonly title: HTMLElement,
    private readonly body: HTMLElement,
    private readonly hooks: PanelHooks,
  ) {}

  get isOpen(): boolean {
    return this.kind !== null;
  }

  async toggle(kind: PanelKind, building?: Building | null): Promise<void> {
    if (this.kind === kind && (kind !== "building" || this.building?.repositoryId === building?.repositoryId)) {
      this.close();
      return;
    }
    await this.open(kind, building);
  }

  async open(kind: PanelKind, building?: Building | null): Promise<void> {
    this.kind = kind;
    this.building = building ?? null;
    this.signature = "";
    this.root.hidden = false;
    this.hooks.setOpen(true);
    await this.reload();
  }

  close(): void {
    if (!this.kind) return;
    this.kind = null;
    this.building = null;
    this.signature = "";
    this.root.hidden = true;
    this.hooks.setOpen(false);
  }

  /** Re-renders the open panel after the strip state changed. */
  async refresh(): Promise<void> {
    if (this.kind) await this.reload();
  }

  private async reload(): Promise<void> {
    try {
      [this.state, this.setup] = await Promise.all([api.getState(), api.setupStatus()]);
    } catch (error) {
      this.body.replaceChildren(h("p", { class: "error" }, api.errorMessage(error)));
      return;
    }
    this.render();
  }

  /** Rows found by the local folder scan; kept across re-renders. */
  private scanList(): HTMLElement | null {
    const results = this.scanResults;
    if (!results) return null;
    const list = h("div", { class: "repo-list" });
    if (results.length === 0) {
      list.append(h("p", { class: "muted" }, "GitHub のリモートがあるフォルダは見つかりませんでした。"));
      return list;
    }
    for (const local of results) {
      const status = h(
        "span",
        { class: "muted" },
        local.repositoryId < 0 ? "未追跡" : local.selected ? "追加済み" : "未選択",
      );
      const add = h("button", { class: "button", type: "button" }, local.selected ? "追加済み" : "追加");
      add.disabled = local.repositoryId < 0 || local.selected;
      add.addEventListener("click", () => {
        void this.run(async () => {
          const all = await api.listRepositories(false, false);
          const selection = new Set(all.filter((repo) => repo.selected).map((repo) => repo.id));
          selection.add(local.repositoryId);
          await api.setRepositorySelection(Array.from(selection));
          local.selected = true;
          status.textContent = "追加済み";
          add.textContent = "追加済み";
          add.disabled = true;
          this.hooks.toast(`${local.fullName} を追加しました`);
          await this.hooks.refresh();
        });
      });
      list.append(
        h(
          "div",
          { class: "repo-row" },
          h("span", { class: "repo-name", title: local.path }, local.fullName),
          status,
          add,
        ),
      );
    }
    return list;
  }

  private render(): void {
    if (!this.kind || !this.state) return;
    const state = this.state;
    const setup = this.setup;
    this.signature = panelSignature(this.kind, state, this.building, setup);
    const titles: Record<PanelKind, string> = {
      settings: setup && !setup.onboardingDone ? "はじめに" : "設定",
      stats: "活動量",
      building: "建物の記録",
    };
    this.title.textContent = titles[this.kind];
    try {
      const children: Child[] = [];
      if (this.kind === "settings") children.push(this.renderSettings(state, setup));
      else if (this.kind === "stats") children.push(this.renderStats(state));
      else if (this.kind === "building") children.push(this.renderBuilding(state));
      this.body.replaceChildren(...children.filter((c): c is Node => c instanceof Node));
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      this.body.replaceChildren(h("p", { class: "muted" }, `パネルを表示できませんでした: ${message}`));
    }
  }

  private repoRow(building: Building): HTMLButtonElement {
    const progress = levelProgress(building.level, building.rewardedCommits);
    const row = h(
      "button",
      { type: "button", class: "repo-row" },
      h(
        "span",
        { class: "repo-main" },
        h("strong", {}, building.name),
        h(
          "span",
          { class: "muted" },
          `${languageLabel(building.language)} · ${relativeTime(building.lastActivityAt)}`,
        ),
      ),
      h(
        "span",
        { class: "repo-side" },
        h("span", { class: "level-badge" }, `lv.${building.level}`),
        h("span", { class: "progress" }, h("span", { style: `width:${progress}%` })),
      ),
    );
    row.addEventListener("click", () => this.hooks.onFocusRepository?.(building.repositoryId));
    return row;
  }

  // ---------------------------------------------------------------- settings

  private renderSettings(state: VillageState, setup: SetupStatus | null): HTMLElement {
    const onboarding = !state.hasToken && !state.demo;
    const sections: Child[] = [];

    if (onboarding) {
      sections.push(
        h(
          "section",
          { class: "card intro" },
          h("h3", {}, "GitHub の活動を村に変える"),
          h(
            "p",
            {},
            "コミット、マージされたPR、完了したIssue、リリースが村の建物とゴールドになります。データはこのPCの中だけに保存され、外部への送信はありません。",
          ),
          h("p", { class: "muted" }, "まずは Fine-grained PAT（Contents / Pull requests / Issues = Read）を登録してください。Classic PAT も使えますが、読み取り専用にはできません。"),
        ),
      );
    }

    // New repositories -----------------------------------------------------
    if (state.newRepositories.length > 0) {
      const adopt = (ids: number[], message: string) => {
        void this.run(async () => {
          const next = await api.adoptNewRepositories(ids);
          this.hooks.toast(message);
          this.commit(next);
        });
      };
      const rows = state.newRepositories.map((repo) =>
        h(
          "div",
          { class: "new-repo-row" },
          h(
            "div",
            { class: "new-repo-main" },
            h("span", { class: "new-repo-name" }, repo.fullName),
            h(
              "span",
              { class: "new-repo-meta" },
              [
                repo.private ? "非公開" : "公開",
                repo.language ? languageLabel(repo.language) : null,
                repo.pushedAt ? `更新 ${relativeTime(repo.pushedAt)}` : null,
              ]
                .filter(Boolean)
                .join(" ・ "),
            ),
          ),
          button("追加", () => adopt([repo.id], `${repo.name} を追加しました`), "button small"),
        ),
      );
      sections.push(
        h(
          "section",
          { class: "card new-repos-card" },
          h("h3", {}, "新しいリポジトリ"),
          h(
            "p",
            { class: "field-hint" },
            "同期で見つかった、まだ追跡していないリポジトリです。追加すると村に家が建ちます。",
          ),
          h("div", { class: "new-repo-list" }, ...rows),
          h(
            "div",
            { class: "new-repo-actions" },
            button(
              "すべて追加",
              () => adopt(state.newRepositories.map((repo) => repo.id), `${state.newRepositories.length} 件を追加しました`),
              "button gold small",
            ),
            button(
              "通知を消す",
              () => {
                void this.run(async () => {
                  const next = await api.dismissNewRepositories();
                  this.commit(next);
                });
              },
              "button quiet small",
            ),
          ),
        ),
      );
    }

    // Repositories ---------------------------------------------------------
    if (state.buildings.length > 0) {
      const repos = [...state.buildings].sort(
        (a, b) => b.level - a.level || b.rewardedCommits - a.rewardedCommits,
      );
      sections.push(
        h(
          "section",
          { class: "card" },
          h("h3", {}, "リポジトリ"),
          h("p", { class: "field-hint" }, "クリックすると村の該当する家に移動します。"),
          h("div", { class: "repo-list" }, ...repos.map((building) => this.repoRow(building))),
        ),
      );
    }

    // Token / account ------------------------------------------------------
    const accountCard = h("section", { class: "card" }, h("h3", {}, "アカウント"));
    if (state.account) {
      accountCard.append(
        h(
          "div",
          { class: "account" },
          state.account.avatarUrl
            ? h("img", { class: "avatar", src: state.account.avatarUrl, alt: "", referrerpolicy: "no-referrer" })
            : h("div", { class: "avatar placeholder" }, "@"),
          h(
            "div",
            {},
            h("strong", {}, state.account.name ?? state.account.login),
            h("div", { class: "muted" }, `@${state.account.login}`),
          ),
        ),
      );
    }
    if (state.hasToken && !this.tokenInputVisible) {
      accountCard.append(
        h(
          "div",
          { class: "row" },
          button("トークンを変更", () => {
            this.tokenInputVisible = true;
            this.render();
          }),
          button("接続を解除", async () => {
            if (!confirm("保存したトークンを削除します。村のデータは残ります。")) return;
            await this.run(async () => {
              await api.clearToken();
              this.tokenInputVisible = true;
              this.hooks.toast("トークンを削除しました");
            });
          }),
        ),
      );
    } else {
      const input = h("input", {
        type: "password",
        class: "text-input",
        placeholder: "ghp_... または github_pat_...",
        autocomplete: "off",
        spellcheck: "false",
      });
      input.value = this.tokenDraft;
      input.addEventListener("input", () => {
        this.tokenDraft = input.value;
      });
      const connect = button(
        "接続する",
        async () => {
          const token = input.value.trim();
          if (!token) {
            this.hooks.toast("トークンを入力してください", "error");
            return;
          }
          await this.run(async () => {
            await api.saveToken(token);
            this.tokenDraft = "";
            input.value = "";
            input.blur();
            this.tokenInputVisible = false;
            this.hooks.toast("接続しました");
            await this.reload();
          });
        },
        "button primary",
      );
      input.addEventListener("keydown", (event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          connect.click();
        }
      });
      accountCard.append(
        field("Personal access token", input, "推奨: Fine-grained PAT（Contents / Pull requests / Issues = Read、Metadata = Read）。トークンは資格情報ストアに保存します。"),
        h(
          "div",
          { class: "row" },
          connect,
          button("Fine-grained の作り方", () => api.openExternal("https://github.com/settings/personal-access-tokens/new")),
          button("Classic の作り方", () => api.openExternal("https://github.com/settings/tokens/new?scopes=repo,read:user&description=Commit%20Village")),
        ),
      );
    }

    if (setup && setup.accounts.length > 1) {
      const select = h("select", { class: "select" });
      for (const account of setup.accounts) {
        const option = h("option", { value: account.login }, `@${account.login}${account.hasToken ? "" : "（トークンなし）"}`);
        if (account.login === setup.active?.login) option.selected = true;
        select.append(option);
      }
      accountCard.append(
        field("保存済みアカウント", select),
        h(
          "div",
          { class: "row" },
          button("このアカウントに切り替え", async () => {
            await this.run(async () => {
              await api.switchAccount(select.value);
              this.hooks.toast("アカウントを切り替えました");
              await this.hooks.refresh();
            });
          }),
        ),
      );
    }
    sections.push(accountCard);

    // Token permissions ----------------------------------------------------
    if (state.hasToken) {
      const auth = state.auth;
      const kindLabel =
        auth?.kind === "classic" ? "Classic PAT" : auth?.kind === "fine-grained" ? "Fine-grained PAT" : "未確認";
      const card = h(
        "section",
        { class: "card" },
        h("h3", {}, "トークンの権限"),
        h(
          "p",
          { class: "muted" },
          `${kindLabel}${auth ? ` ・ ${auth.readOnly ? "読み取り専用" : "書き込み権限あり"}` : ""}${
            auth ? ` ・ 最終確認 ${relativeTime(auth.checkedAt)}` : ""
          }`,
        ),
      );
      if (auth && auth.scopes.length > 0) {
        const chips = h("div", { class: "scope-chips" });
        for (const scope of auth.scopes) chips.append(h("span", { class: "scope-chip" }, scope));
        card.append(chips);
      }
      if (auth) {
        for (const warning of auth.warnings) card.append(h("p", { class: "warning" }, warning));
      }
      card.append(
        h(
          "div",
          { class: "row" },
          button(
            "権限を再チェック",
            async () => {
              await this.run(async () => {
                const report = await api.checkTokenPermissions();
                this.hooks.toast(
                  report ? `${report.kind} を確認しました` : "確認できるトークンがありません",
                  report ? "ok" : "error",
                );
                await this.hooks.refresh();
              });
            },
            "button",
          ),
          button("権限の説明", () =>
            api.openExternal("https://github.com/tonbiattack/commit-village#github-トークンの権限"),
          ),
        ),
      );
      sections.push(card);
    }

    // Repositories ---------------------------------------------------------
    if (state.hasToken) {
      const repoCard = h("section", { class: "card" }, h("h3", {}, "対象リポジトリ"));
      repoCard.append(
        h(
          "p",
          { class: "muted" },
          `${state.sync.selectedRepositories} 件を選択中。未選択のリポジトリは村に反映されません。`,
        ),
        h(
          "div",
          { class: "row" },
          checkbox("プライベートも表示", this.includePrivate, (checked) => {
            this.includePrivate = checked;
            void this.loadRepos(true);
          }),
          button(
            this.repos ? "再読み込み" : "リポジトリを読み込む",
            () => void this.loadRepos(false),
            "button",
          ),
        ),
      );
      if (this.repoError) repoCard.append(h("p", { class: "error" }, this.repoError));
      if (this.repos) {
        if (this.repos.length === 0) {
          repoCard.append(h("p", { class: "muted" }, "リポジトリが見つかりませんでした。"));
        } else {
          const list = h("div", { class: "repo-list" });
          for (const repo of this.repos) {
            const box = h("input", { type: "checkbox" });
            box.checked = repo.selected;
            box.dataset.repoId = String(repo.id);
            list.append(
              h(
                "label",
                { class: "repo-row" },
                box,
                h(
                  "span",
                  { class: "repo-name" },
                  repo.fullName,
                  repo.private ? h("span", { class: "badge" }, "private") : null,
                ),
                h("span", { class: "repo-lang" }, languageLabel(repo.language)),
              ),
            );
          }
          repoCard.append(list);
          repoCard.append(
            h(
              "div",
              { class: "row" },
              button(
                "選択を保存",
                async () => {
                  const ids = Array.from(list.querySelectorAll<HTMLInputElement>("input[data-repo-id]"))
                    .filter((input) => input.checked)
                    .map((input) => Number(input.dataset.repoId));
                  await this.run(async () => {
                    await api.setRepositorySelection(ids);
                    this.hooks.toast("対象リポジトリを保存しました");
                    await this.hooks.refresh();
                  });
                },
                "button primary",
              ),
            ),
          );
        }
      }
      repoCard.append(
        h("h4", {}, "ローカルのフォルダから探す"),
        h(
          "p",
          { class: "muted" },
          "GitHub のリモートが設定された Git フォルダを探して、追跡対象に追加できます（読み取りのみ）。",
        ),
        h(
          "div",
          { class: "row" },
          button("ローカルのリポジトリを探す", async () => {
            await this.run(async () => {
              this.scanResults = await api.scanLocalRepositories();
              this.render();
            });
          }),
        ),
        this.scanList() ?? "",
      );
      sections.push(repoCard);
    }

    // Display --------------------------------------------------------------
    const displayCard = h("section", { class: "card" }, h("h3", {}, "表示"));
    const interval = h("select", { class: "select" });
    for (const minutes of [5, 15, 30, 60, 120]) {
      const option = h("option", { value: String(minutes) }, `${minutes} 分ごと`);
      if (state.settings.syncIntervalMinutes === minutes) option.selected = true;
      interval.append(option);
    }
    interval.addEventListener("change", () => {
      void this.updateSetting("sync_interval_minutes", interval.value);
    });
    displayCard.append(field("自動同期の間隔", interval));

    const sizeRow = h("div", { class: "preset-row" });
    const sizePresets: [string, number, number][] = [
      ["コンパクト", 700, 160],
      ["標準", 1200, 220],
      ["ゆったり", 1700, 300],
    ];
    for (const [label, width, height] of sizePresets) {
      const active = state.settings.windowWidth === width && state.settings.windowHeight === height;
      sizeRow.append(button(label, () => void this.applySize(width, height), active ? "preset active" : "preset"));
    }
    const widthInput = h("input", { type: "range", min: "560", max: "2400", step: "20" });
    widthInput.value = String(state.settings.windowWidth);
    widthInput.addEventListener("change", () => void this.updateSetting("window_width", widthInput.value));
    const heightInput = h("input", { type: "range", min: "160", max: "420", step: "10" });
    heightInput.value = String(state.settings.windowHeight);
    heightInput.addEventListener("change", () => void this.updateSetting("window_height", heightInput.value));
    displayCard.append(
      field("ウィンドウの大きさ", sizeRow, "画面の好きな大きさに変えられます。位置はドラッグで移動します。"),
      field(`幅 ${state.settings.windowWidth}px`, widthInput),
      field(`高さ ${state.settings.windowHeight}px`, heightInput),
      checkbox("鑑賞モード（HUDと名前を隠す）", state.settings.appreciation, (checked) => void this.updateSetting("appreciation", checked)),
      checkbox("トレイにしまって起動", state.settings.startHidden, (checked) => void this.updateSetting("start_hidden", checked)),
      checkbox("常に手前に表示", state.settings.alwaysOnTop, (checked) => void this.updateSetting("always_on_top", checked)),
      checkbox("マウス操作を透過", state.settings.clickThrough, (checked) => void this.updateSetting("click_through", checked)),
      checkbox("アニメーション", state.settings.animations, (checked) => void this.updateSetting("animations", checked)),
      checkbox("低電力モード", state.settings.lowPower, (checked) => void this.updateSetting("low_power", checked)),
      checkbox("トークン演出", state.settings.tokenEffects, (checked) => void this.updateSetting("token_effects", checked)),
      checkbox("村人のおしゃべり", state.settings.chatter, (checked) => void this.updateSetting("chatter", checked)),
      checkbox("ランダムイベント", state.settings.randomEvents, (checked) => void this.updateSetting("events_enabled", checked)),
      checkbox("プライベートリポジトリ名を隠す", state.settings.maskPrivate, (checked) => void this.updateSetting("mask_private", checked)),
    );
    sections.push(displayCard);

    // Notifications --------------------------------------------------------
    const notifyCard = h("section", { class: "card" }, h("h3", {}, "通知"));
    const presetField = h("div", { class: "scenery-field" }, h("span", { class: "scenery-label" }, "通知の量"));
    const presetGroup = h("div", { class: "preset-row" });
    const notificationPresets: [string, string, string][] = [
      ["aggregate", "まとめて", "同じタイミングの通知を1件にまとめます。"],
      ["important", "重要のみ", "レベルアップだけを通知します。"],
      ["off", "オフ", "デスクトップ通知を表示しません。"],
    ];
    for (const [id, label] of notificationPresets) {
      const active = state.settings.notificationPreset === id;
      presetGroup.append(
        button(label, () => void this.updateSetting("notification_preset", id), active ? "preset active" : "preset"),
      );
    }
    presetField.append(presetGroup);
    notifyCard.append(
      presetField,
      h(
        "p",
        { class: "hint" },
        "「まとめて」は複数の通知を1件にまとめます。「重要のみ」はレベルアップだけ、「オフ」は通知しません。下の個別設定と組み合わせて使います。",
      ),
      checkbox("デイリーボーナス", state.settings.notifyDailyBonus, (checked) => void this.updateSetting("notify_daily_bonus", checked)),
      checkbox("レベルアップ", state.settings.notifyLevelUp, (checked) => void this.updateSetting("notify_level_up", checked)),
      checkbox("クエスト達成", state.settings.notifyQuestReady, (checked) => void this.updateSetting("notify_quest_ready", checked)),
    );
    sections.push(notifyCard);

    // Balance --------------------------------------------------------------
    const balanceCard = h("section", { class: "card" }, h("h3", {}, "ゲームバランス"));
    const presetRow = h("div", { class: "preset-row" });
    const presets: { id: string; label: string; description: string }[] = [
      { id: "standard", label: "標準", description: "ふつうの速さで村が育ちます。" },
      {
        id: "heavy",
        label: "大量AI活動",
        description: "1日に何百コミットもする人向け。レベルが上がりにくくなります。",
      },
    ];
    for (const preset of presets) {
      const active = state.settings.balancePreset === preset.id;
      const node = button(
        preset.label,
        async () => {
          await this.run(async () => {
            const next = await api.setBalancePreset(preset.id);
            this.hooks.toast(`バランスを「${preset.label}」にしました`);
            this.commit(next);
          });
        },
        active ? "preset active" : "preset",
      );
      if (active) node.title = preset.description;
      presetRow.append(node);
    }
    balanceCard.append(
      presetRow,
      h(
        "p",
        { class: "field-hint" },
        "切り替えてもゴールド・装飾・コミット履歴は消えません。保存済みのコミット数からレベルだけ再計算します。",
      ),
    );
    sections.push(balanceCard);

    // Prestige -------------------------------------------------------------
    const prestigeCard = h("section", { class: "card prestige-card" }, h("h3", {}, "転生"));
    prestigeCard.append(
      h("p", { class: "muted" }, "村をたたんで、永続ボーナス「名声」に変えます。ゴールドと装飾はリセットされますが、コミット・実績・記録は残ります。"),
      h(
        "div",
        { class: "prestige-stats" },
        h("span", {}, "名声 " + state.prestige.renown),
        h("span", {}, "生産 +" + Math.round((state.prestige.multiplier - 1) * 100) + "%"),
        h("span", {}, "累計 " + state.prestige.totalCommits + " / " + state.prestige.requiredCommits),
      ),
      h("p", { class: "muted" }, "今回の獲得: +" + state.prestige.gain + " 名声"),
    );
    const prestigeButton = button(
      state.prestige.canPrestige
        ? "転生する"
        : "転生まで あと " + (state.prestige.requiredCommits - state.prestige.totalCommits) + " コミット",
      () => {
        if (!state.prestige.canPrestige) return;
        if (!confirm("転生するとゴールドと装飾がリセットされます。コミット・実績・記録は残ります。")) return;
        void this.run(async () => {
          try {
            const next = await api.prestige();
            this.hooks.toast("転生しました。名声ボーナスが加わりました");
            this.commit(next);
          } catch (error) {
            this.hooks.toast(api.errorMessage(error), "error");
          }
        });
      },
    );
    prestigeButton.disabled = !state.prestige.canPrestige;
    prestigeCard.append(prestigeButton);
    sections.push(prestigeCard);

    // Villages -------------------------------------------------------------
    const villageCard = h("section", { class: "card" }, h("h3", {}, "村"));
    villageCard.append(
      h(
        "p",
        { class: "muted" },
        "村はリポジトリのグループです。切り替えると、その村の建物と成長だけが表示されます。ゴールド・履歴・実績は共通です。",
      ),
    );
    const villageAction = (label: string, run: () => Promise<void>) =>
      button(label, () => {
        void this.run(async () => {
          try {
            await run();
          } catch (error) {
            this.hooks.toast(api.errorMessage(error), "error");
          }
        });
      });
    for (const village of state.villages) {
      const row = h("div", { class: "village-row" });
      row.append(
        h("strong", {}, village.name),
        h("span", { class: "muted" }, village.repoCount + " リポジトリ"),
      );
      if (village.active) {
        row.append(h("span", { class: "village-active" }, "表示中"));
      } else {
        row.append(
          villageAction("表示", async () => {
            const next = await api.setActiveVillage(village.id);
            this.hooks.toast("「" + village.name + "」に切り替えました");
            this.commit(next);
          }),
        );
      }
      row.append(
        villageAction("改名", async () => {
          const name = window.prompt("新しい村の名前", village.name);
          if (!name) return;
          const next = await api.renameVillage(village.id, name);
          this.hooks.toast("村の名前を変更しました");
          this.commit(next);
        }),
      );
      if (state.villages.length > 1) {
        row.append(
          villageAction("削除", async () => {
            if (!confirm("「" + village.name + "」を削除します。リポジトリは別の村へ移ります。")) {
              return;
            }
            const next = await api.deleteVillage(village.id);
            this.hooks.toast("村を削除しました");
            this.commit(next);
          }),
        );
      }
      villageCard.append(row);
    }
    villageCard.append(
      villageAction("＋ 新しい村", async () => {
        const name = window.prompt("新しい村の名前", "新しい村");
        if (!name) return;
        const next = await api.createVillage(name);
        this.hooks.toast("村を作成しました");
        this.commit(next);
      }),
    );
    const activeVillage = state.villages.find((village) => village.active);
    if (activeVillage) {
      const selected = new Set(
        state.villageRepositories
          .filter((repo) => repo.villageId === activeVillage.id)
          .map((repo) => repo.id),
      );
      const repoBox = h(
        "div",
        { class: "village-repos" },
        h("p", { class: "field-label" }, "「" + activeVillage.name + "」に表示するリポジトリ"),
      );
      if (!state.villageRepositories.length) {
        repoBox.append(h("p", { class: "muted" }, "表示できるリポジトリがありません"));
      } else {
        const search = h("input", {
          type: "search",
          class: "text-input village-repo-search",
          placeholder: "リポジトリ名で検索",
        });
        search.value = this.villageRepoQuery;
        search.setAttribute("aria-label", "村に表示するリポジトリを検索");
        const summary = h("p", { class: "field-hint" });
        const list = h("div", { class: "village-repo-list" });
        const renderList = () => {
          const searching = this.villageRepoQuery.trim().length > 0;
          const matches = searching
            ? searchRepositories(state.villageRepositories, this.villageRepoQuery)
            : state.villageRepositories.filter((repo) => selected.has(repo.id));
          matches.sort((left, right) => left.fullName.localeCompare(right.fullName));
          summary.textContent = searching
            ? `検索結果 ${matches.length} 件`
            : `表示中 ${selected.size} 件（名前で検索して追加できます）`;
          list.replaceChildren();
          if (matches.length === 0) {
            list.append(
              h(
                "p",
                { class: "muted" },
                searching
                  ? "一致するリポジトリがありません。"
                  : "まだリポジトリを表示していません。名前で検索して追加できます。",
              ),
            );
            return;
          }
          for (const repo of matches) {
            const shown = selected.has(repo.id);
            const toggle = button(
              shown ? "表示をやめる" : "追加",
              () => {
                if (shown) selected.delete(repo.id);
                else selected.add(repo.id);
                void this.run(async () => {
                  const next = await api.setVillageRepositories(activeVillage.id, [...selected]);
                  this.hooks.toast(
                    shown
                      ? `${repo.fullName} を村の表示から外しました`
                      : `${repo.fullName} を村に追加しました`,
                  );
                  this.commit(next);
                });
              },
              shown ? "button ghost" : "button",
            );
            list.append(
              h(
                "div",
                { class: "village-repo-item" },
                h("span", { class: "village-repo-name", title: repo.fullName }, repo.fullName),
                shown ? h("span", { class: "village-active" }, "表示中") : null,
                toggle,
              ),
            );
          }
        };
        search.addEventListener("input", () => {
          this.villageRepoQuery = search.value;
          renderList();
        });
        renderList();
        repoBox.append(summary, search, list);
      }
      villageCard.append(repoBox);
    }
    sections.push(villageCard);
    sections.push(this.specializationCard(state));

    // Facilities -----------------------------------------------------------
    const facilityCard = h("section", { class: "card" }, h("h3", {}, "施設"));
    facilityCard.append(
      h("p", { class: "muted" }, "ゴールドで施設を強化すると、生産が永続で増えます。"),
    );
    for (const facility of state.facilities) {
      const row = h("div", { class: "facility-row" });
      row.append(
        h(
          "div",
          { class: "facility-text" },
          h("strong", {}, facility.name),
          h("p", { class: "muted" }, facility.description),
        ),
        h("span", { class: "facility-level" }, "Lv " + facility.level + " / " + facility.maxLevel),
        h(
          "span",
          { class: "facility-effect" },
          "生産 +" + facility.effectPercent + "%" +
            (facility.nextEffectPercent === null ? "" : " → +" + facility.nextEffectPercent + "%"),
        ),
      );
      if (facility.nextCost === null) {
        row.append(h("span", { class: "muted" }, "最大"));
      } else {
        const cost = facility.nextCost;
        const upgrade = button("強化 " + cost + "G", () => {
          void this.run(async () => {
            try {
              const next = await api.upgradeFacility(facility.id);
              this.hooks.toast(facility.name + " を強化しました");
              this.commit(next);
            } catch (error) {
              this.hooks.toast(api.errorMessage(error), "error");
            }
          });
        });
        upgrade.disabled = state.wallet.gold < cost;
        row.append(upgrade);
      }
      facilityCard.append(row);
    }
    sections.push(facilityCard);

    // Land -----------------------------------------------------------------
    const landCard = h("section", { class: "card" }, h("h3", {}, "土地"));
    landCard.append(
      h(
        "p",
        { class: "muted" },
        "村の外側に区画を広げます（" +
          state.land.plots +
          " / " +
          state.land.max +
          "）。購入した区画は村の右端に並びます。",
      ),
    );
    if (state.land.nextCost === null) {
      landCard.append(h("p", { class: "muted" }, "すべての区画を購入済みです。"));
    } else {
      const cost = state.land.nextCost;
      const buy = button("土地を購入 " + cost + "G", () => {
        void this.run(async () => {
          try {
            const next = await api.buyLand();
            this.hooks.toast("土地を購入しました");
            this.commit(next);
          } catch (error) {
            this.hooks.toast(api.errorMessage(error), "error");
          }
        });
      });
      buy.disabled = state.wallet.gold < cost;
      landCard.append(buy);
    }
    sections.push(landCard);

    // Scenery --------------------------------------------------------------
    const sceneryCard = h("section", { class: "card" }, h("h3", {}, "景観"));
    const pickScenery = (patch: { timeOfDay?: string; season?: string; weather?: string }) => {
      void this.run(async () => {
        const settings = this.state?.settings;
        if (!settings) return;
        const next = await api.setScenery(
          patch.timeOfDay ?? settings.timeOfDay,
          patch.season ?? settings.season,
          patch.weather ?? settings.weather,
        );
        this.hooks.toast("景観を変更しました");
        this.commit(next);
      });
    };
    const sceneryChips = (
      label: string,
      current: string,
      options: [string, string][],
      onPick: (id: string) => void,
    ) => {
      const field = h("div", { class: "scenery-field" }, h("span", { class: "scenery-label" }, label));
      const group = h("div", { class: "preset-row" });
      for (const [id, text] of options) {
        const active = current === id;
        group.append(button(text, () => onPick(id), active ? "preset active" : "preset"));
      }
      field.append(group);
      return field;
    };
    sceneryCard.append(
      h(
        "div",
        { class: "scenery-row" },
        sceneryChips(
          "時間帯",
          state.settings.timeOfDay,
          [
            ["auto", "自動"],
            ["morning", "朝"],
            ["day", "昼"],
            ["evening", "夕"],
            ["night", "夜"],
          ],
          (id) => pickScenery({ timeOfDay: id }),
        ),
        sceneryChips(
          "季節",
          state.settings.season,
          [
            ["auto", "自動"],
            ["spring", "春"],
            ["summer", "夏"],
            ["autumn", "秋"],
            ["winter", "冬"],
          ],
          (id) => pickScenery({ season: id }),
        ),
        sceneryChips(
          "天候",
          state.settings.weather,
          [
            ["auto", "自動"],
            ["clear", "晴れ"],
            ["rain", "雨"],
            ["snow", "雪"],
          ],
          (id) => pickScenery({ weather: id }),
        ),
      ),
      h(
        "p",
        { class: "field-hint" },
        "「自動」は端末の時刻・季節に合わせます。固定すると再起動後もその景観のままです。天候の雨・雪は低負荷モードでは止まります。",
      ),
    );
    sections.push(sceneryCard);

    // Backfill history -----------------------------------------------------
    const backfillCard = h("section", { class: "card" }, h("h3", {}, "過去の取り込み"));
    const backfill = state.backfill;
    const pickBackfillDays = (days: number) => {
      void this.run(async () => {
        try {
          const next = await api.setBackfillDays(days);
          this.commit(next);
        } catch (error) {
          this.hooks.toast(api.errorMessage(error), "error");
        }
      });
    };
    const startBackfill = (days: number) => {
      void this.run(async () => {
        try {
          const next = await api.backfillHistory(days);
          this.hooks.toast("過去のコミットを取り込んでいます");
          this.commit(next);
        } catch (error) {
          this.hooks.toast(api.errorMessage(error), "error");
        }
      });
    };
    const backfillDaysRow = h(
      "div",
      { class: "scenery-field" },
      h("span", { class: "scenery-label" }, "期間"),
    );
    const backfillDayGroup = h("div", { class: "preset-row" });
    for (const [days, text] of [
      [30, "30日"],
      [90, "90日"],
      [365, "365日"],
    ] as [number, string][]) {
      backfillDayGroup.append(
        button(
          text,
          () => pickBackfillDays(days),
          days === state.backfillDays ? "preset active" : "preset",
        ),
      );
    }
    backfillDaysRow.append(backfillDayGroup);
    backfillCard.append(
      h(
        "p",
        { class: "muted" },
        "過去のコミットを遡って取り込みます。取り込み済みのコミットは二重に数えません。",
      ),
      backfillDaysRow,
    );
    if (backfill) {
      const percent =
        backfill.total > 0 ? Math.round((backfill.done / backfill.total) * 100) : 0;
      const statusText =
        backfill.status === "running"
          ? "取り込み中: " + backfill.done + "/" + backfill.total + " リポジトリ・" + backfill.commits + " コミット"
          : backfill.status === "done"
            ? "完了: " + backfill.commits + " コミット・" + backfill.gold + " ゴールド"
            : backfill.status === "error"
              ? "失敗: " + (backfill.message ?? "不明なエラー")
              : "未実行";
      backfillCard.append(
        h(
          "div",
          { class: "backfill-progress" },
          h("div", { class: "backfill-bar", style: "width:" + percent + "%" }),
        ),
        h("p", { class: "field-hint" }, statusText),
      );
    }
    const backfillActions = h("div", { class: "row-actions" });
    const runBackfill = button(
      backfill?.status === "running" ? "取り込み中…" : "過去を取り込む",
      () => startBackfill(state.backfillDays),
    );
    runBackfill.disabled = backfill?.status === "running";
    backfillActions.append(runBackfill, button("状態を更新", () => this.reload(), "linkish"));
    backfillCard.append(
      backfillActions,
      h(
        "p",
        { class: "field-hint" },
        "レート制限に当たると途中で止まります。30日→90日→365日の順に試すのがおすすめです。",
      ),
    );
    sections.push(backfillCard);

    // Placement ------------------------------------------------------------
    const placementCard = h("section", { class: "card" }, h("h3", {}, "村の配置"));
    placementCard.append(
      h(
        "p",
        { class: "field-hint" },
        "村の建物と装飾はドラッグで動かせます。位置は保存され、次に起動したときも同じ場所に並びます。自動配置に戻すこともできます。",
      ),
      h(
        "div",
        { class: "preset-row" },
        button("配置を自動に戻す", () => {
          void this.run(async () => {
            const next = await api.resetPlacements();
            this.hooks.toast("配置を自動に戻しました");
            this.commit(next);
          });
        }),
      ),
    );
    sections.push(placementCard);

    // Agents ---------------------------------------------------------------
    const agentsCard = h("section", { class: "card" }, h("h3", {}, "AIエージェント"));
    agentsCard.append(
      h(
        "p",
        { class: "muted" },
        "村人として表示するエージェントを登録できます。名前と状態は手入力で、外部への送信はありません。登録がなければ、これまでどおり通常の村人だけが動きます。",
      ),
    );
    const agentList = h("div", { class: "agent-list" });
    if (state.agents.length === 0) {
      agentList.append(h("p", { class: "field-hint" }, "まだ登録されていません。"));
    }
    for (const agent of state.agents) {
      const statusSelect = h("select", { class: "agent-status", "aria-label": `${agent.name} の状態` });
      for (const status of AGENT_STATUSES) {
        const option = h("option", { value: status }, agentStatusLabel(status));
        if (agent.status === status) option.selected = true;
        statusSelect.append(option);
      }
      statusSelect.addEventListener("change", () => {
        void this.run(async () => {
          const next = await api.updateAgent(agent.id, statusSelect.value);
          this.commit(next);
        });
      });
      const jobSelect = h("select", {
        class: "agent-job",
        "aria-label": `${agent.name} の職業`,
      });
      for (const job of AGENT_JOBS) {
        const option = h("option", { value: job }, `${agentJobIcon(job)} ${agentJobLabel(job)}`);
        if (agent.job === job) option.selected = true;
        jobSelect.append(option);
      }
      jobSelect.addEventListener("change", () => {
        void this.run(async () => {
          const next = await api.setAgentJob(agent.id, jobSelect.value as AgentJob);
          this.hooks.toast(`${agent.name} は${agentJobLabel(jobSelect.value)}になりました`);
          this.commit(next);
        });
      });
      const repo = agent.repositoryId
        ? state.buildings.find((b) => b.repositoryId === agent.repositoryId)?.name ?? "リポジトリ"
        : "未割当";
      const actions = h("div", { class: "agent-actions" });
      if (agent.retiredAt) {
        actions.append(
          button(
            "復帰",
            () => {
              void this.run(async () => {
                const next = await api.returnAgent(agent.id);
                this.hooks.toast(`${agent.name} が村に戻りました`);
                this.commit(next);
              });
            },
            "linkish",
          ),
        );
      } else {
        actions.append(
          button(
            "引退",
            () => {
              void this.run(async () => {
                const next = await api.removeAgent(agent.id);
                this.hooks.toast(`${agent.name} は引退しました（経歴は残ります）`);
                this.commit(next);
              });
            },
            "linkish",
          ),
        );
      }
      const fill = h("span", { class: "agent-xp-fill" });
      fill.style.width = `${Math.round(careerProgress(agent.xp, agent.level) * 100)}%`;
      const career = h("div", { class: "agent-career" });
      for (const event of agent.career.slice(0, 3)) {
        career.append(
          h(
            "span",
            { class: "career-chip", title: `${relativeTime(event.at)} ${event.detail}` },
            careerLabel(event.kind),
          ),
        );
      }
      const rowClass = agent.retiredAt ? "agent-row retired" : "agent-row";
      agentList.append(
        h(
          "div",
          { class: rowClass },
          h("span", { class: `agent-dot ${agent.status}` }),
          h(
            "div",
            { class: "agent-main" },
            h(
              "div",
              { class: "agent-line" },
              h("span", { class: "agent-name" }, agent.name),
              h("span", { class: "agent-level" }, `Lv${agent.level}`),
              h("span", { class: "agent-xp muted" }, `${agent.xp} XP`),
            ),
            h(
              "div",
              { class: "agent-line" },
              jobSelect,
              statusSelect,
              h("span", { class: "agent-repo muted" }, repo),
            ),
            h("span", { class: "agent-xp-bar" }, fill),
            career,
          ),
          actions,
        ),
      );
    }
    agentsCard.append(agentList);

    const nameInput = h("input", {
      type: "text",
      placeholder: "例: Claude",
      maxlength: "24",
      "aria-label": "エージェントの名前",
    });
    const addStatus = h("select", { class: "agent-status", "aria-label": "エージェントの状態" });
    for (const status of AGENT_STATUSES) {
      addStatus.append(h("option", { value: status }, agentStatusLabel(status)));
    }
    const addJob = h("select", { class: "agent-job", "aria-label": "エージェントの職業" });
    for (const job of AGENT_JOBS) {
      addJob.append(h("option", { value: job }, `${agentJobIcon(job)} ${agentJobLabel(job)}`));
    }
    const addRepo = h("select", { class: "agent-repo-select", "aria-label": "割り当てるリポジトリ" });
    addRepo.append(h("option", { value: "" }, "未割当"));
    for (const building of state.buildings) {
      addRepo.append(h("option", { value: String(building.repositoryId) }, building.name));
    }
    const add = button(
      "追加",
      () => {
        void this.run(async () => {
          const repoId = addRepo.value ? Number(addRepo.value) : null;
          const next = await api.addAgent(nameInput.value, addStatus.value, repoId, addJob.value as AgentJob);
          this.hooks.toast(`${nameInput.value.trim() || "エージェント"} を村人にしました`);
          this.commit(next);
        });
      },
      "primary",
    );
    agentsCard.append(h("div", { class: "agent-form" }, nameInput, addStatus, addJob, addRepo, add));
    sections.push(agentsCard);
    sections.push(this.relationsCard(state));
    sections.push(this.expeditionCard(state));
    sections.push(this.tradeCard(state));
    sections.push(this.agentStatsCard(state));
    sections.push(this.storyCard());
    sections.push(this.publicCard());
    sections.push(this.agentToolsCard(state));

    // Decorations ----------------------------------------------------------
    if (state.catalog.length > 0) {
      const decorations = h("div", { class: "deco-grid" });
      for (const item of state.catalog) decorations.append(this.decorationButton(item, state));
      sections.push(
        h(
          "section",
          { class: "card" },
          h("h3", {}, "装飾"),
          h(
            "p",
            { class: "muted" },
            `ゴールドで村に飾りを追加できます。1つごとに生産 +5%（最大 +35%、現在 +${state.wallet.incomeBonusPercent}%）。`,
          ),
          decorations,
        ),
      );
    }

    // Landmarks ------------------------------------------------------------
    const landmarkRows = h("div", { class: "landmark-list" });
    for (const item of LANDMARKS) {
      const built = state.totals.commitsSeen >= item.threshold;
      landmarkRows.append(
        h(
          "div",
          { class: `landmark${built ? " built" : ""}` },
          h("span", { class: "landmark-name" }, item.name),
          h(
            "span",
            { class: "landmark-req" },
            built ? "建設済み" : `累計 ${item.threshold.toLocaleString("ja-JP")} コミット`,
          ),
        ),
      );
    }
    sections.push(
      h(
        "section",
        { class: "card" },
        h("h3", {}, "記念施設"),
        h(
          "p",
          { class: "muted" },
          `追跡コミットの累計が増えると特別な建物が建ちます（現在 ${state.totals.commitsSeen.toLocaleString("ja-JP")} コミット）。`,
        ),
        landmarkRows,
      ),
    );

    // Seasonal harvest -----------------------------------------------------
    const seasonal = state.seasonal;
    const seasonalRows = h("div", { class: "seasonal-list" });
    for (const item of seasonal.items) {
      seasonalRows.append(
        h(
          "div",
          { class: "seasonal-row" },
          h("span", { class: "seasonal-name" }, item.name),
          h("span", { class: "seasonal-desc" }, item.description),
          h(
            "span",
            { class: "seasonal-count" },
            item.today
              ? seasonal.collectedToday
                ? "今日は集めました"
                : "今日の実り"
              : `${item.count} 個`,
          ),
        ),
      );
    }
    sections.push(
      h(
        "section",
        { class: "card" },
        h("h3", {}, "季節の収集"),
        h(
          "p",
          { class: "muted" },
          `いまは${seasonal.label}。1日1つ、村に実る季節の実りを集められます（1個 +60G）。`,
        ),
        seasonalRows,
      ),
    );

    // Local Git ------------------------------------------------------------
    {
      const card = h("section", { class: "card" }, h("h3", {}, "ローカルGit"));
      card.append(
        h(
          "p",
          { class: "muted" },
          "登録したフォルダのコミットを数秒で村に反映します（未pushでも可）。読み取り専用で監視し、push後のGitHub同期とはSHAで重複排除します。",
        ),
      );
      const rows = h("div", { class: "local-list" });
      const options = state.villageRepositories.map((repo) => ({
        id: repo.id,
        label: repo.fullName,
      }));
      for (const local of state.localRepos) {
        const select = document.createElement("select");
        select.className = "local-select";
        select.setAttribute("aria-label", `${local.path} の割り当て`);
        const none = document.createElement("option");
        none.value = "";
        none.textContent = "割り当てなし（記録のみ）";
        select.append(none);
        for (const option of options) {
          const node = document.createElement("option");
          node.value = String(option.id);
          node.textContent = option.label;
          select.append(node);
        }
        select.value = local.repositoryId ? String(local.repositoryId) : "";
        select.addEventListener("change", () => {
          void this.run(async () => {
            await api.setLocalRepoRepository(local.id, select.value ? Number(select.value) : null);
            this.hooks.toast("割り当てを変更しました");
            await this.hooks.refresh();
          });
        });
        rows.append(
          h(
            "div",
            { class: "local-row" },
            h("div", { class: "local-path", title: local.path }, local.path),
            h(
              "div",
              { class: "local-controls" },
              select,
              checkbox("監視", local.enabled, (checked) => {
                void this.run(async () => {
                  await api.setLocalRepoEnabled(local.id, checked);
                  await this.hooks.refresh();
                });
              }),
              button(
                "削除",
                () => {
                  void this.run(async () => {
                    await api.removeLocalRepo(local.id);
                    this.hooks.toast("監視をやめました");
                    await this.hooks.refresh();
                  });
                },
                "button",
              ),
            ),
            local.lastError ? h("p", { class: "error" }, local.lastError) : null,
          ),
        );
      }
      if (state.localRepos.length === 0) {
        rows.append(h("p", { class: "muted" }, "まだ監視しているフォルダはありません。"));
      }
      const pathInput = h("input", {
        type: "text",
        class: "local-input",
        placeholder: "C:\\path\\to\\repo",
      });
      const assign = document.createElement("select");
      assign.className = "local-select";
      assign.setAttribute("aria-label", "追加するフォルダの割り当て");
      const assignNone = document.createElement("option");
      assignNone.value = "";
      assignNone.textContent = "割り当てなし";
      assign.append(assignNone);
      for (const option of options) {
        const node = document.createElement("option");
        node.value = String(option.id);
        node.textContent = option.label;
        assign.append(node);
      }
      card.append(
        rows,
        h(
          "div",
          { class: "local-form" },
          pathInput,
          assign,
          button(
            "監視を追加",
            () => {
              void this.run(async () => {
                const path = pathInput.value.trim();
                if (!path) {
                  this.hooks.toast("フォルダを入力してください", "error");
                  return;
                }
                await api.addLocalRepo(path, assign.value ? Number(assign.value) : null);
                pathInput.value = "";
                this.hooks.toast("監視を開始しました");
                await this.hooks.refresh();
              });
            },
            "primary",
          ),
        ),
        h(
          "div",
          { class: "row" },
          button(
            "今すぐ確認",
            () => {
              void this.run(async () => {
                const count = await api.pollLocalRepos();
                this.hooks.toast(
                  count > 0 ? `${count} 件を反映しました` : "新しいコミットはありません",
                );
                await this.hooks.refresh();
              });
            },
            "button",
          ),
        ),
        h(
          "p",
          { class: "muted" },
          "worktree はフォルダごとに登録してください。WSL は見えるパス（\\\\wsl$\\...）を指定します。監視を止めている間のコミットは、再開後の確認でまとめて反映されます。割り当てなしのフォルダは記録だけで、報酬は発生しません。",
        ),
      );
      sections.push(card);
    }

    // Building kinds -------------------------------------------------------
    const kindRows = h("div", { class: "kind-list" });
    for (const building of state.buildings) {
      const select = document.createElement("select");
      select.className = "kind-select";
      select.setAttribute("aria-label", `${building.name} の建物の種類`);
      const options: Array<{ value: string; label: string }> = [
        { value: "", label: `自動（${kindLabel(building.kind)}）` },
        ...KIND_OPTIONS.map((option) => ({ value: option.value, label: option.label })),
      ];
      for (const option of options) {
        const node = document.createElement("option");
        node.value = option.value;
        node.textContent = option.label;
        node.selected = option.value === ""
          ? !building.kindManual
          : building.kindManual && option.value === building.kind;
        select.append(node);
      }
      select.addEventListener("change", () => {
        void this.run(async () => {
          const value = select.value === "" ? null : (select.value as BuildingKind);
          const next = await api.setBuildingKind(building.repositoryId, value);
          this.hooks.toast("建物の外観を変更しました");
          this.commit(next);
        });
      });
      kindRows.append(
        h("div", { class: "kind-row" }, h("span", { class: "kind-name" }, building.name), select),
      );
    }
    sections.push(
      h(
        "section",
        { class: "card" },
        h("h3", {}, "建物の種類"),
        h(
          "p",
          { class: "muted" },
          "言語と名前に合わせて外観を自動で決めます。違う見た目にしたいときだけ選び直してください。",
        ),
        kindRows,
      ),
    );

    // Building evolutions ---------------------------------------------------
    const evoRows = h("div", { class: "evo-list" });
    for (const building of state.buildings) {
      const tiers = building.evolutions ?? [];
      if (tiers.length === 0) continue;
      const row = h(
        "div",
        { class: "evo-row" },
        h(
          "div",
          { class: "evo-head" },
          h("span", { class: "evo-name" }, building.name),
          h("span", { class: "evo-level" }, `Lv ${building.level}`),
        ),
      );
      for (const tier of tiers) {
        const line = h(
          "div",
          { class: "evo-tier" },
          h(
            "span",
            { class: "evo-tier-label" },
            `進化${tier.tier === 1 ? "①" : "②"} Lv${tier.requiredLevel}`,
          ),
        );
        if (tier.chosen) {
          const picked = tier.options.find((option) => option.id === tier.chosen);
          line.append(
            h(
              "span",
              { class: "evo-chosen" },
              picked ? `${picked.name}・生産 +${picked.bonusPercent}%` : tier.chosen,
            ),
          );
        } else {
          for (const option of tier.options) {
            const affordable = building.level >= tier.requiredLevel && state.wallet.gold >= option.cost;
            const node = button(
              `${option.name} ${option.cost}G・+${option.bonusPercent}%`,
              () => {
                void this.run(async () => {
                  const next = await api.evolveBuilding(building.repositoryId, tier.tier, option.id);
                  this.hooks.toast(`${option.name} に進化しました`);
                  this.commit(next);
                });
              },
              `evo-button${affordable ? "" : " disabled"}`,
            );
            node.disabled = !affordable;
            node.title = option.description;
            line.append(node);
          }
        }
        row.append(line);
      }
      evoRows.append(row);
    }
    if (evoRows.childElementCount > 0) {
      sections.push(
        h(
          "section",
          { class: "card" },
          h("h3", {}, "建物の進化"),
          h(
            "p",
            { class: "muted" },
            "建物は Lv3 と Lv6 で進化先を選べます。選ぶと生産が増えますが、やり直しはできません。",
          ),
          evoRows,
        ),
      );
    }

    // Demo / data ----------------------------------------------------------
    const dataCard = h("section", { class: "card" }, h("h3", {}, "データ"));
    const backupInput = h("input", {
      type: "text",
      class: "local-input",
      placeholder: "既定: データフォルダ\\backups",
    });
    backupInput.value = state.settings.backupDir;
    backupInput.setAttribute("aria-label", "バックアップの保存先");
    dataCard.append(
      checkbox("デモモード", state.settings.demoMode, async (checked) => {
        await this.run(async () => {
          await api.setDemoMode(checked);
          this.hooks.toast(checked ? "デモ村を表示しています" : "実データに戻しました");
          await this.hooks.refresh();
        });
      }),
      h(
        "p",
        { class: "field-hint" },
        "デモは架空のアカウントで動きます。実データとは分離され、解除すると元の村に戻ります。",
      ),
      checkbox("自動バックアップ（1日1回・7世代）", state.settings.backupEnabled, (checked) =>
        void this.updateSetting("backup_enabled", checked),
      ),
      h(
        "div",
        { class: "local-form" },
        backupInput,
        button("保存先を保存", async () => {
          const value = backupInput.value.trim();
          await this.run(async () => {
            const next = await api.updateSettings({ backup_dir: value } as unknown as Partial<PublicSettings>);
            this.hooks.toast(value ? "保存先を変更しました" : "保存先を既定に戻しました");
            this.commit(next);
          });
        }),
      ),
      h(
        "p",
        { class: "field-hint" },
        state.settings.backupLastDate
          ? `最後のバックアップ: ${state.settings.backupLastDate}`
          : "まだバックアップはありません。",
      ),
      h(
        "div",
        { class: "row" },
        button("今すぐバックアップ", async () => {
          await this.run(async () => {
            const path = await api.backupNow();
            this.hooks.toast(path ? `バックアップを保存しました: ${path}` : "バックアップを保存できませんでした");
            await this.hooks.refresh();
          });
        }),
      ),
      h(
        "div",
        { class: "row" },
        button(
          "ローカルデータを削除",
          async () => {
            if (!confirm("村・ゴールド・同期履歴を削除します。トークンも削除されます。元に戻せません。")) return;
            await this.run(async () => {
              await api.deleteLocalData();
              this.hooks.toast("ローカルデータを削除しました");
              await this.hooks.refresh();
            });
          },
          "button danger",
        ),
      ),
    );
    sections.push(dataCard);

    // Sync status ----------------------------------------------------------
    const sync = state.sync;
    const syncCard = h("section", { class: "card" }, h("h3", {}, "同期"));
    syncCard.append(
      h(
        "dl",
        { class: "facts" },
        h("dt", {}, "最終成功"),
        h("dd", {}, sync.lastSuccessAt ? relativeTime(sync.lastSuccessAt) : "まだ同期していません"),
        h("dt", {}, "選択中"),
        h("dd", {}, `${sync.selectedRepositories} / ${sync.availableRepositories} リポジトリ`),
        h("dt", {}, "レート制限"),
        h("dd", {}, sync.rateRemaining === null ? "未取得" : `残り ${sync.rateRemaining} 回`),
      ),
    );
    if (sync.lastError) syncCard.append(h("p", { class: "error" }, sync.lastError));
    syncCard.append(
      h(
        "div",
        { class: "row" },
        button("今すぐ同期", async () => {
          await this.run(async () => {
            const report = await api.syncNow();
            this.hooks.toast(
              report.errors.length > 0
                ? `同期完了（${report.errors.length} 件の警告）`
                : `+${formatGold(report.gold)} ゴールド`,
            );
            await this.hooks.refresh();
          });
        }, "button primary"),
      ),
    );
    sections.push(syncCard);

    sections.push(
      h(
        "p",
        { class: "about muted" },
        "Commit Village 0.1.0 — MIT License。GitHub の公式アプリではありません。",
      ),
    );

    return h("div", { class: "stack" }, ...sections);
  }

  private publicCard(): HTMLElement {
    const card = h("section", { class: "card" }, h("h3", {}, "公開用スナップショット"));
    card.append(
      h(
        "p",
        { class: "muted" },
        "村のようすを公開用のJSONにできます。トークンやローカルパスは含みません。非公開リポジトリ名は「非公開リポジトリ」に置き換えます。",
      ),
    );
    const preview = h(
      "div",
      { class: "public-preview" },
      h("p", { class: "field-hint" }, "まだ読み込んでいません。"),
    );
    const load = h("button", { class: "ghost", type: "button" }, "プレビュー");
    load.addEventListener("click", async () => {
      try {
        const snapshot = await api.publicSnapshot();
        preview.replaceChildren(
          h(
            "p",
            { class: "public-summary" },
            `${snapshot.who}・${snapshot.season}・建物 ${snapshot.totals.buildings}・累計 ${snapshot.totals.commits.toLocaleString('ja-JP')}コミット・${formatGold(snapshot.gold)}G`,
          ),
        );
        const list = h("div", { class: "public-houses" });
        for (const house of snapshot.houses) {
          list.append(
            h(
              "span",
              { class: `public-house${house.private ? " is-private" : ""}` },
              `${house.name} Lv${house.level}`,
            ),
          );
        }
        preview.append(list);
      } catch (error) {
        this.hooks.toast(`プレビューできませんでした: ${String(error)}`);
      }
    });
    const save = h("button", { class: "primary", type: "button" }, "JSONを保存");
    save.addEventListener("click", async () => {
      try {
        const path = await api.savePublicSnapshot();
        this.hooks.toast(`スナップショットを保存しました: ${path}`);
      } catch (error) {
        this.hooks.toast(`保存できませんでした: ${String(error)}`);
      }
    });
    card.append(h("div", { class: "share-actions" }, load, save), preview);
    return card;
  }

  /** City-wide policy: one free, instantly switchable choice per village. */
  private specializationCard(state: VillageState): HTMLElement {
    const card = h("section", { class: "card" }, h("h3", {}, "都市の方針"));
    card.append(
      h(
        "p",
        { class: "muted" },
        "村全体の特色をひとつ選びます。切り替えは無料でいつでもでき、選ばなかった方針の進み具合は失われません。",
      ),
    );
    const grid = h("div", { class: "specialization-grid" });
    for (const spec of SPECIALIZATIONS) {
      const active = (state.specialization || "none") === spec.id;
      const button = h(
        "button",
        {
          class: active ? "specialization-option active" : "specialization-option",
          type: "button",
          title: spec.detail,
          disabled: state.demo,
        },
        h("strong", {}, spec.name),
        h("span", {}, spec.detail),
      );
      button.addEventListener("click", async () => {
        try {
          const next = await api.setVillageSpecialization(spec.id);
          this.commit(next);
        } catch (error) {
          console.error("specialization", error);
        }
      });
      grid.append(button);
    }
    card.append(grid);
    if (state.demo) {
      card.append(h("p", { class: "muted" }, "デモ中は変更できません。"));
    }
    return card;
  }

  private relationsCard(state: VillageState): HTMLElement {
    const card = h("section", { class: "card" }, h("h3", {}, "村人同士"));
    card.append(
      h(
        "p",
        { class: "muted" },
        "同じリポジトリを担当する村人の関係です。ゲーム上の演出で、実際のAI同士の通信ではありません。",
      ),
    );
    if (state.relations.length === 0) {
      card.append(
        h(
          "p",
          { class: "field-hint" },
          "まだ関係は生まれていません。同じリポジトリに村人を割り当てると、少しずつ仲良くなります。",
        ),
      );
      return card;
    }
    const labels: Record<string, string> = {
      acquaintance: "知り合い",
      friends: "友人",
      close: "親友",
    };
    for (const relation of state.relations.slice(0, 6)) {
      card.append(
        h(
          "div",
          { class: "relation-row" },
          h(
            "div",
            { class: "relation-head" },
            h("strong", {}, `${relation.aName} × ${relation.bName}`),
            h("span", { class: `relation-tier ${relation.tier}` }, labels[relation.tier] ?? relation.tier),
            h("span", { class: "muted" }, relation.repository),
          ),
          h(
            "div",
            { class: "relation-meter" },
            h("span", { style: `width:${relation.affinity}%` }),
          ),
          h("div", { class: "field-hint" }, `${relation.event}（${relation.affinity}/100）`),
        ),
      );
    }
    if (state.relations.length > 6) {
      card.append(h("p", { class: "field-hint" }, `ほか ${state.relations.length - 6} 組`));
    }
    return card;
  }

  private agentStatsCard(state: VillageState): HTMLElement {
    const card = h("section", { class: "card" }, h("h3", {}, "活動量"));
    card.append(
      h(
        "p",
        { class: "muted" },
        "エージェントの作業時間を状態の切り替えから集計します。30分を超える空白は作業時間に数えません。",
      ),
    );
    if (state.agentStats.length === 0) {
      card.append(h("p", { class: "field-hint" }, "まだ記録がありません。状態を切り替えると集計が始まります。"));
      return card;
    }
    for (const stat of state.agentStats) {
      const max = Math.max(1, ...stat.busy);
      const bars = h("div", { class: "agent-stat-bars" });
      for (const seconds of stat.busy) {
        const height = Math.max(2, Math.round((seconds / max) * 26));
        bars.append(h("span", { class: "agent-stat-bar", style: `height:${height}px` }));
      }
      card.append(
        h(
          "div",
          { class: "agent-stat" },
          h(
            "div",
            { class: "agent-stat-head" },
            h("strong", {}, stat.name),
            h("span", { class: `agent-stat-status ${stat.status}` }, agentStatusLabel(stat.status)),
            h(
              "span",
              { class: "agent-stat-figure" },
              `今日 ${minutes(stat.activeToday)}・今週 ${minutes(stat.activeWeek)}・完了 ${stat.completionsWeek}${
                stat.tokensToday > 0 || stat.tokensWeek > 0
                  ? `・トークン ${formatTokens(stat.tokensToday)}（今週 ${formatTokens(stat.tokensWeek)}）`
                  : ''
              }`,
            ),
          ),
          bars,
        ),
      );
    }
    return card;
  }

  private expeditionCard(state: VillageState): HTMLElement {
    const card = h(
      "section",
      { class: "card" },
      h("h3", {}, "遠征"),
      h(
        "p",
        { class: "muted" },
        "村人を1〜3人選んで、1〜2分の小さな冒険に出せます。結果は自動で戻り、失敗しても村人も素材も失いません。",
      ),
    );
    if (state.demo) {
      card.append(h("p", { class: "field-hint" }, "デモモードでは遠征できません。"));
      return card;
    }
    const villagers = state.agents.filter((agent) => !agent.retiredAt);
    if (villagers.length === 0) {
      card.append(
        h("p", { class: "field-hint" }, "先に上の「AIエージェント」で村人を登録すると、遠征に出せます。"),
      );
      return card;
    }

    const status = h("div", { class: "expedition-status" });
    const materialsLine = h("p", { class: "expedition-materials muted" });
    card.append(materialsLine, status);

    const chosen = new Set<number>();
    const partyBoxes = h("div", { class: "expedition-party" });
    for (const agent of villagers) {
      const input = h("input", { type: "checkbox" });
      input.addEventListener("change", () => {
        if (input.checked) {
          if (chosen.size >= 3) {
            input.checked = false;
            this.hooks.toast("遠征できるのは3人までです", "error");
            return;
          }
          chosen.add(agent.id);
        } else {
          chosen.delete(agent.id);
        }
        syncStart();
      });
      partyBoxes.append(
        h(
          "label",
          { class: "expedition-chip" },
          input,
          h("span", {}, agent.name),
          h("span", { class: "muted" }, `Lv${agent.level} ${agentJobLabel(agent.job)}`),
        ),
      );
    }

    const destination = h("select", { "aria-label": "目的地" });
    for (const option of Object.entries(EXPEDITION_DESTINATIONS)) {
      destination.append(h("option", { value: option[0] }, `${option[1].name}（${option[1].hint}）`));
    }
    const policy = h("select", { "aria-label": "方針" });
    for (const option of Object.entries(EXPEDITION_POLICIES)) {
      policy.append(h("option", { value: option[0] }, `${option[1].name}（${option[1].hint}）`));
    }

    const gearBox = h("div", { class: "expedition-gear" });
    const gearInputs = new Map<string, HTMLInputElement>();
    const gearShop = h("div", { class: "expedition-shop" });
    const start = button("遠征に出す", () => {
      void this.run(async () => {
        const gear = [...gearInputs.entries()].filter(([, input]) => input.checked).map(([id]) => id);
        await api.expeditionStart([...chosen], destination.value, policy.value, gear);
        this.hooks.toast("遠征に出発しました");
        await refresh(true);
      });
    }, "primary");

    card.append(
      h("div", { class: "expedition-form" },
        h("p", { class: "field-label" }, "パーティ（最大3人）"),
        partyBoxes,
        h("div", { class: "expedition-selects" },
          field("目的地", destination),
          field("方針", policy),
        ),
        h("p", { class: "field-label" }, "装備"),
        gearBox,
        gearShop,
        start,
      ),
    );

    const syncStart = () => {
      start.disabled = chosen.size === 0 || current?.run?.status === "running";
    };

    let current: ExpeditionState | null = null;
    let previousStatus: string | null = null;
    const renderGear = () => {
      if (!current) return;
      gearBox.replaceChildren();
      gearInputs.clear();
      if (current.gear.length === 0) {
        gearBox.append(h("span", { class: "field-hint" }, "まだ装備がありません。下から買えます。"));
      }
      for (const id of current.gear) {
        const input = h("input", { type: "checkbox" });
        gearInputs.set(id, input);
        gearBox.append(
          h("label", { class: "expedition-chip" }, input, h("span", {}, expeditionGearLabel(id)),
            h("span", { class: "muted" }, EXPEDITION_GEAR[id]?.hint ?? "")),
        );
      }
      gearShop.replaceChildren();
      for (const item of current.gearShop) {
        if (current.gear.includes(item.id)) continue;
        const buy = button(`${expeditionGearLabel(item.id)}を買う ${item.cost}G`, () => {
          void this.run(async () => {
            await api.expeditionBuyGear(item.id);
            this.hooks.toast(`${expeditionGearLabel(item.id)}を手に入れました`);
            await refresh(true);
            await this.hooks.refresh();
          });
        }, "button small");
        gearShop.append(h("div", { class: "expedition-shop-row" }, buy,
          h("span", { class: "muted" }, EXPEDITION_GEAR[item.id]?.hint ?? "")));
      }
    };

    const refresh = async (reloadGear: boolean) => {
      try {
        current = await api.expeditionState();
      } catch {
        status.replaceChildren(h("p", { class: "field-hint" }, "遠征のようすを読み込めませんでした。"));
        return;
      }
      if (reloadGear) renderGear();
      const run = current.run;
      const parts = Object.entries(current.materials)
        .filter(([, qty]) => qty > 0)
        .map(([id, qty]) => `${EXPEDITION_MATERIALS[id] ?? id}×${qty}`);
      materialsLine.textContent = parts.length > 0 ? `素材: ${parts.join("・")}` : "素材: まだありません";

      status.replaceChildren();
      if (!run) {
        status.append(h("p", { class: "field-hint" }, "まだ遠征の記録はありません。"));
      } else {
        const dest = EXPEDITION_DESTINATIONS[run.destination]?.name ?? run.destination;
        const pol = EXPEDITION_POLICIES[run.policy]?.name ?? run.policy;
        const now = Math.floor(Date.now() / 1000);
        const total = Math.max(1, run.endsAt - run.startedAt);
        const progress = run.status === "done" ? 100 : pct(now - run.startedAt, total);
        const countdown = run.status === "done" ? "帰還済み" : `あと ${Math.max(0, run.endsAt - now)} 秒`;
        const head = h("div", { class: "expedition-head" },
          h("strong", {}, `${dest}・${pol}`),
          h("span", { class: `expedition-state ${run.status}` }, countdown),
        );
        status.append(head);
        status.append(
          h("div", { class: "expedition-bar" }, h("span", { style: `width:${progress}%` })),
        );
        const log = h("ul", { class: "expedition-log" });
        for (const line of run.log.slice(-6)) {
          log.append(h("li", {}, h("span", { class: "muted" }, relativeTime(line.at)), line.text));
        }
        status.append(log);
        if (run.status === "done") {
          const material = run.rewardMaterial ? (EXPEDITION_MATERIALS[run.rewardMaterial] ?? run.rewardMaterial) : "";
          const reward = run.outcome === "success"
            ? `成功: ${material}×${run.rewardQty ?? 0}・${run.rewardGold ?? 0}G`
            : `撤退: ${material}×${run.rewardQty ?? 0}（失ったものはありません）`;
          status.append(h("p", { class: `expedition-result ${run.outcome ?? ""}` }, reward));
        }
      }
      if (run?.status === "done" && previousStatus === "running") void this.hooks.refresh();
      previousStatus = run?.status ?? null;
      syncStart();
    };

    const timer = window.setInterval(() => {
      if (!card.isConnected) {
        window.clearInterval(timer);
        return;
      }
      void refresh(false);
    }, 4000);

    void refresh(true);
    return card;
  }

  private tradeCard(state: VillageState): HTMLElement {
    const card = h(
      "section",
      { class: "card" },
      h("h3", {}, "交易と旅人"),
      h(
        "p",
        { class: "muted" },
        "遠征で集めた素材をゴールドに交換できます。旅人は、公開用スナップショットを貼って迎えるとお土産を持ってきます。どちらもこのPCの中だけで完結し、外部へは何も送りません。",
      ),
    );
    if (state.demo) {
      card.append(h("p", { class: "field-hint" }, "デモモードでは交易できません。"));
      return card;
    }

    const stockLine = h("p", { class: "muted" }, "手持ち素材を読み込み中…");
    card.append(stockLine);

    const offers = h("div", { class: "trade-offers" });
    card.append(offers);

    const buildOffers = (materials: Record<string, number>) => {
      offers.replaceChildren();
      for (const offer of state.trade.offers) {
        const have = materials[offer.material] ?? 0;
        const label = h(
          "span",
          {},
          `${EXPEDITION_MATERIALS[offer.material] ?? offer.material}×${offer.cost} → ${offer.gold}G`,
        );
        const trade = button("交換する", () => {
          void this.run(async () => {
            await api.tradeOffer(offer.id);
            this.hooks.toast(`${offer.gold}Gを受け取りました`);
            await refresh(true);
          });
        }, "button small");
        trade.disabled = offer.remaining <= 0 || have < offer.cost;
        offers.append(
          h(
            "div",
            { class: "trade-offer" },
            h(
              "div",
              { class: "trade-offer-text" },
              label,
              h("span", { class: "muted" }, `今日あと${offer.remaining}回・手持ち${have}`),
            ),
            trade,
          ),
        );
      }
    };

    const visitors = h("ul", { class: "trade-visitors" });
    card.append(
      h("p", { class: "field-label" }, `旅人を迎える（今日あと${state.trade.visitsRemaining}村・1村${state.trade.visitGold}G）`),
      h(
        "p",
        { class: "field-hint" },
        "相手の「公開用スナップショット」をコピーして貼り付けてください。同じ村は1回だけ、1日2村までです。",
      ),
    );
    const snapshot = h("textarea", {
      class: "trade-snapshot",
      rows: "3",
      placeholder: "公開用スナップショットのJSONを貼り付け",
    }) as HTMLTextAreaElement;
    const welcome = button("迎える", () => {
      void this.run(async () => {
        const json = snapshot.value.trim();
        if (!json) {
          this.hooks.toast("スナップショットを貼り付けてください", "error");
          return;
        }
        await api.visitVillage(json);
        snapshot.value = "";
        this.hooks.toast("旅人がお土産を持ってきました");
        await refresh(true);
      });
    }, "primary");
    welcome.disabled = state.trade.visitsRemaining <= 0;
    card.append(snapshot, welcome, h("p", { class: "field-label" }, "最近の旅人"));
    if (state.trade.visitors.length === 0) {
      visitors.append(h("li", { class: "field-hint" }, "まだ旅人は来ていません。"));
    }
    for (const visitor of state.trade.visitors) {
      visitors.append(
        h(
          "li",
          {},
          h("span", {}, visitor.who),
          h("span", { class: "muted" }, ` ${visitor.commits}コミット・${relativeTime(visitor.at)}`),
        ),
      );
    }
    card.append(visitors);

    const refresh = async (rebuild: boolean) => {
      if (rebuild) await this.hooks.refresh();
      try {
        const expedition = await api.expeditionState();
        buildOffers(expedition.materials);
        const parts = Object.entries(expedition.materials)
          .filter(([, qty]) => qty > 0)
          .map(([id, qty]) => `${EXPEDITION_MATERIALS[id] ?? id}×${qty}`);
        stockLine.textContent = parts.length > 0 ? `手持ち素材: ${parts.join("・")}` : "手持ち素材: まだありません（遠征で集められます）";
      } catch {
        stockLine.textContent = "手持ち素材を読み込めませんでした（遠征の記録があるか確認してください）";
      }
    };
    void refresh(false);
    return card;
  }

  private storyCard(): HTMLElement {
    const card = h(
      "section",
      { class: "card" },
      h("h3", {}, "村の年代記"),
      h(
        "p",
        { class: "muted" },
        "新しいリポジトリは開拓、PRのマージは完成式、リリースは祭り、バグ修正ラベル付きのIssueはバグ退治として残ります。同じ種類が短時間に続いたときは件数をまとめます。",
      ),
    );
    const list = h("div", { class: "story-list" });
    list.append(h("p", { class: "field-hint" }, "読み込み中…"));
    card.append(list);
    void api
      .storyList()
      .then((stories) => {
        list.replaceChildren();
        if (stories.length === 0) {
          list.append(h("p", { class: "field-hint" }, "まだ物語はありません。同期すると村の歩みが残ります。"));
          return;
        }
        for (const story of stories) list.append(storyRow(story));
      })
      .catch(() => {
        list.replaceChildren(h("p", { class: "field-hint" }, "年代記を読み込めませんでした。"));
      });
    return card;
  }

  private agentToolsCard(state: VillageState): HTMLElement {
    const card = h(
      "section",
      { class: "card" },
      h("h3", {}, "AI ツール連携"),
      h(
        "p",
        { class: "muted" },
        "Claude Code / OpenCode の設定にフックを追加すると、作業中の村人が自動で動きます。DSH は手動設定です。",
      ),
    );
    const rows = h("div", { class: "tool-list" });
    for (const tool of state.agentTools) {
      const pill = h(
        "span",
        { class: `pill ${tool.configured ? "ok" : tool.supported ? "" : "muted"}` },
        tool.configured ? "設定済み" : tool.supported ? "未設定" : "手動",
      );
      const actions = h("div", { class: "tool-actions" });
      if (tool.supported && tool.id !== "test") {
        actions.append(
          button(
            "設定を確認",
            () => {
              void this.run(async () => {
                const preview = await api.previewAgentTool(tool.id);
                toolPreview = `${preview.path}\n\n--- 変更前 ---\n${preview.before}\n\n--- 変更後 ---\n${preview.after}`;
                await this.reload();
              });
            },
            "button small",
          ),
          button(
            tool.configured ? "設定を解除" : "設定する",
            () => {
              void this.run(async () => {
                const next = tool.configured
                  ? await api.revertAgentTool(tool.id)
                  : await api.applyAgentTool(tool.id);
                void next;
                this.hooks.toast(`${tool.name} を${tool.configured ? "解除" : "設定"}しました`);
                await this.reload();
              });
            },
            "button small primary",
          ),
        );
      }
      rows.append(
        h(
          "div",
          { class: "tool-row" },
          h("div", { class: "tool-head" }, h("strong", {}, tool.name), pill),
          h("code", { class: "tool-path" }, tool.path),
          h("span", { class: "muted" }, tool.detail),
          tool.backup ? h("span", { class: "muted" }, `バックアップ: ${tool.backup}`) : "",
          actions,
        ),
      );
    }
    card.append(rows);
    if (toolPreview) {
      card.append(h("pre", { class: "tool-preview" }, toolPreview));
    }
    card.append(
      h(
        "div",
        { class: "card-actions" },
        button(
          "接続テスト",
          () => {
            void this.run(async () => {
              const result = await api.testAgentTool();
              this.hooks.toast(result.message);
            });
          },
          "button small",
        ),
      ),
    );
    return card;
  }

  private decorationButton(item: Decoration, state: VillageState): HTMLElement {
    if (item.owned) {
      return h("div", { class: "deco owned" }, h("strong", {}, item.name), h("span", { class: "muted" }, "設置済み"));
    }
    return h(
      "div",
      { class: "deco" },
      h("strong", {}, item.name),
      h("span", { class: "muted" }, item.description),
      button(
        `${formatGold(item.cost)} G`,
        async () => {
          await this.run(async () => {
            try {
              const next = await api.buyDecoration(item.id);
              this.hooks.toast(`${item.name} を設置しました`);
              this.commit(next);
            } catch (error) {
              this.hooks.toast(api.errorMessage(error), "error");
            }
          });
        },
        state.wallet.gold >= item.cost ? "button small" : "button small disabled",
      ),
    );
  }

  private async loadHistory(wrap: HTMLElement): Promise<void> {
    try {
      const history = await api.growthHistory(120);
      wrap.replaceChildren();
      if (history.length < 2) {
        wrap.append(h("p", { class: "muted" }, "2日分たまるとグラフが出ます。"));
        return;
      }
      const width = 260;
      const height = 56;
      const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
      svg.setAttribute("class", "sparkline");
      svg.setAttribute("role", "img");
      svg.setAttribute("aria-label", "ゴールドとコミットの推移");
      const line = (points: string, className: string) => {
        const polyline = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
        polyline.setAttribute("points", points);
        polyline.setAttribute("class", className);
        svg.append(polyline);
      };
      line(sparkline(history.map((frame) => frame.gold), width, height), "spark-gold");
      line(sparkline(history.map((frame) => frame.commitsRewarded), width, height), "spark-commits");
      const first = history[0];
      const last = history[history.length - 1];
      wrap.append(
        svg,
        h(
          "p",
          { class: "muted" },
          `${first.day} — ${last.day} · ${history.length}日分 · ${last.buildings}棟`,
        ),
      );
    } catch (error) {
      wrap.replaceChildren(h("p", { class: "muted" }, `履歴を読めません: ${api.errorMessage(error)}`));
    }
  }


  // ------------------------------------------------------------------ stats

  private questRow(quest: Quest): HTMLElement {
    const ratio = Math.min(100, Math.round((quest.progress / Math.max(1, quest.target)) * 100));
    const reached = quest.progress >= quest.target;
    const action = quest.claimed
      ? h("span", { class: "quest-done" }, "受取済み")
      : button(
          reached ? "受け取る" : "未達",
          () => {
            void (async () => {
              try {
                const next = await api.claimQuest(quest.id);
                this.hooks.toast(`${quest.title}: +${quest.reward} G`);
                this.commit(next);
              } catch (error) {
                this.hooks.toast(api.errorMessage(error), "error");
              }
            })();
          },
          reached ? "button primary" : "button ghost",
        );
    return h(
      "div",
      { class: "quest-row" },
      h(
        "div",
        { class: "quest-main" },
        h(
          "div",
          { class: "quest-head" },
          h("span", { class: "quest-title" }, quest.title),
          h("span", { class: "quest-reward" }, `+${quest.reward} G`),
        ),
        h("div", { class: "quest-bar" }, h("div", { class: "quest-fill", style: `width:${ratio}%` })),
        h("span", { class: "quest-progress" }, `${quest.progress} / ${quest.target}`),
      ),
      action,
    );
  }

  private renderStats(state: VillageState): HTMLElement {
    const stats = state.stats;
    const days = this.lastSevenDays(state);
    const max = Math.max(1, ...days.map((day) => day.count));
    const chart = h("div", { class: "chart" });
    for (const day of days) {
      chart.append(
        h(
          "div",
          { class: "bar", title: `${day.label}: ${day.count} コミット` },
          h("span", { class: "chart-value" }, day.count > 0 ? String(day.count) : ""),
          h("div", { class: "fill", style: `height:${Math.max(4, pct(day.count, max))}%` }),
          h("span", { class: "day" }, day.label),
        ),
      );
    }

    const wallet = state.wallet;
    return h(
      "div",
      { class: "stack" },
      h(
        "section",
        { class: "card" },
        h("h3", {}, "ゴールド"),
        h("p", { class: "big" }, `${formatGold(wallet.gold)} G`),
        h("p", { class: "muted" }, `生産 ${formatRate(wallet.perHour)}`),
      ),
      h(
        "section",
        { class: "card" },
        h("h3", {}, "直近7日"),
        chart,
        h(
          "div",
          { class: "periods" },
          this.period("今日", stats.today),
          this.period("7日", stats.week),
          this.period("30日", stats.month),
          this.period("累計", stats.total),
        ),
      ),
      h(
        "section",
        { class: "card quests-card" },
        h("h3", {}, "クエスト"),
        h(
          "p",
          { class: "muted" },
          "実際の活動だけで進みます。期間をまたぐと進捗はリセットされ、報酬は期間ごとに一度だけ受け取れます。",
        ),
        h(
          "div",
          { class: "quest-group" },
          h("h4", {}, "デイリー"),
          ...state.quests.filter((quest) => quest.period === "daily").map((quest) => this.questRow(quest)),
        ),
        h(
          "div",
          { class: "quest-group" },
          h("h4", {}, "ウィークリー"),
          ...state.quests.filter((quest) => quest.period === "weekly").map((quest) => this.questRow(quest)),
        ),
      ),
      h(
        "section",
        { class: "card" },
        h("h3", {}, "イベント"),
        h(
          "dl",
          { class: "facts" },
          h("dt", {}, "PR マージ"),
          h("dd", {}, String(stats.prMerges)),
          h("dt", {}, "Issue 完了"),
          h("dd", {}, String(stats.issuesClosed)),
          h("dt", {}, "リリース"),
          h("dd", {}, String(stats.releases)),
          h("dt", {}, "活動リポジトリ"),
          h("dd", {}, String(stats.activeRepos)),
          h("dt", {}, "建物"),
          h("dd", {}, String(state.totals.buildings)),
        ),
      ),
      h(
        "section",
        { class: "card achievements-card" },
        h("h3", {}, `実績 ${state.achievements.filter((item) => item.unlocked).length}/${state.achievements.length}`),
        h("p", { class: "muted" }, "村の営みが評価されるとゴールドがもらえます。"),
        h("div", { class: "achievements" }, ...state.achievements.map((item) => this.achievementRow(item))),
      ),
      h(
        "section",
        { class: "card rare-card" },
        h("h3", {}, `村人図鑑 ${state.rare.filter((item) => item.unlockedAt !== null).length}/${state.rare.length}`),
        h("p", { class: "muted" }, "条件を満たすと村に住みつきます。同期すると、ときどき旅人が立ち寄ります。"),
        h("div", { class: "rare-grid" }, ...state.rare.map((item) => this.rareRow(item))),
      ),
        h(
          "section",
          { class: "card" },
          h("h3", {}, "成長の記録"),
          h("p", { class: "muted" }, "毎日1回、村の様子を記録しています。"),
          (() => {
            const wrap = h("div", { class: "history" }, h("p", { class: "muted" }, "読み込み中..."));
            void this.loadHistory(wrap);
            return wrap;
          })(),
          h(
            "div",
            { class: "row" },
            button("タイムラプス再生", () => window.dispatchEvent(new CustomEvent("cv:timelapse"))),
            button("絵葉書を保存", () => window.dispatchEvent(new CustomEvent("cv:save-image"))),
            button("説明文をコピー", () => window.dispatchEvent(new CustomEvent("cv:copy-caption"))),
            button("一覧をCSVで保存", async () => {
              await this.run(async () => {
                const path = await api.exportCommitsCsv();
                this.hooks.toast(`CSVを保存しました: ${path}`);
              });
            }),
          ),
        ),
      h(
        "section",
        { class: "card" },
        h("h3", {}, "同期"),
        h(
          "dl",
          { class: "facts" },
          h("dt", {}, "最終成功"),
          h("dd", {}, state.sync.lastSuccessAt ? relativeTime(state.sync.lastSuccessAt) : "未同期"),
          h("dt", {}, "登録コミット"),
          h("dd", {}, String(state.totals.commitsSeen)),
          h("dt", {}, "報酬対象"),
          h("dd", {}, String(state.totals.commitsRewarded)),
          h("dt", {}, "イベント"),
          h("dd", {}, String(state.totals.events)),
        ),
      ),
    );
  }

  private rareRow(item: RareVillager): HTMLElement {
    const unlocked = item.unlockedAt !== null;
    const tag = item.rarity === "legendary" ? "伝説" : item.rarity === "rare" ? "レア" : "ふつう";
    return h(
      "div",
      { class: `rare-row rarity-${item.rarity}${unlocked ? "" : " locked"}` },
      h("span", { class: "rare-dot" }, unlocked ? "●" : "○"),
      h("div", { class: "rare-body" }, h("span", { class: "rare-name" }, unlocked ? item.name : "???"), h("span", { class: "rare-hint" }, item.hint)),
      h("span", { class: "rare-tag" }, tag),
    );
  }

  private achievementRow(item: Achievement): HTMLElement {
    const ratio = item.target > 0 ? Math.min(1, item.progress / item.target) : 1;
    return h(
      "div",
      { class: `achievement${item.unlocked ? " unlocked" : ""}` },
      h("span", { class: "achievement-name" }, item.name),
      h("span", { class: "achievement-reward" }, item.unlocked ? `+${formatGold(item.reward)} G 獲得` : `+${formatGold(item.reward)} G`),
      h("span", { class: "achievement-desc" }, item.description),
      h("div", { class: "achievement-bar" }, h("span", { style: `width:${Math.round(ratio * 100)}%` })),
      h(
        "span",
        { class: "achievement-progress" },
        item.unlocked ? "達成" : `${formatGold(item.progress)} / ${formatGold(item.target)}`,
      ),
    );
  }

  private period(label: string, value: number): HTMLElement {
    return h("div", { class: "period" }, h("strong", {}, String(value)), h("span", {}, label));
  }

  private lastSevenDays(state: VillageState): { label: string; count: number }[] {
    const map = new Map(state.stats.days.map((day) => [day.date, day.count]));
    const result: { label: string; count: number }[] = [];
    const now = new Date();
    for (let offset = 6; offset >= 0; offset -= 1) {
      const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - offset);
      const key = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
      result.push({
        label: `${date.getMonth() + 1}/${date.getDate()}`,
        count: map.get(key) ?? 0,
      });
    }
    return result;
  }

  // --------------------------------------------------------------- building

  private renderBuilding(state: VillageState): HTMLElement {
    const building = this.building;
    if (!building) return h("p", { class: "muted" }, "建物を選択してください。");
    const levelSpan = building.nextLevelAt - building.rewardedCommits;
    return h(
      "div",
      { class: "stack" },
      h(
        "section",
        { class: "card" },
        h("h3", {}, building.name),
        h("p", { class: "muted" }, `${building.owner} / ${languageLabel(building.language)}`),
        h(
          "div",
          { class: "level" },
          h("span", { class: "level-badge" }, `Lv ${building.level}`),
          h("div", { class: "progress" }, h("div", { class: "progress-fill", style: `width:${Math.round(levelProgress(building.level, building.rewardedCommits) * 100)}%` })),
        ),
        h(
          "p",
          { class: "muted" },
          `次のレベルまで ${Math.max(0, levelSpan)} コミット（累計 ${building.rewardedCommits} / ${building.nextLevelAt}）`,
        ),
        h(
          "dl",
          { class: "facts" },
          h("dt", {}, "報酬対象コミット"),
          h("dd", {}, String(building.rewardedCommits)),
          h("dt", {}, "取得コミット"),
          h("dd", {}, String(building.totalCommits)),
          h("dt", {}, "最終活動"),
          h("dd", {}, building.lastActivityAt ? relativeTime(building.lastActivityAt) : "—"),
          h("dt", {}, "公開範囲"),
          h("dd", {}, building.private ? "プライベート" : "公開"),
        ),
        h(
          "div",
          { class: "row" },
          building.htmlUrl
            ? button("GitHub で開く", () => api.openExternal(building.htmlUrl as string))
            : null,
          button("活動量を見る", () => void this.open("stats")),
        ),
      ),
      (building.recentPrs ?? []).length > 0
        ? h(
            "section",
            { class: "card" },
            h("h3", {}, "関連PR"),
            h("p", { class: "muted" }, "コミットメッセージから拾ったプルリクエストです。"),
            h(
              "div",
              { class: "pr-list" },
              ...(building.recentPrs ?? []).map((pull) => {
                const link = h(
                  "button",
                  { class: "pr-link", type: "button", title: pull.message },
                  h("strong", {}, `#${pull.number}`),
                  h("span", {}, pull.message.split("\n")[0]),
                );
                link.addEventListener("click", () => void api.openExternal(pull.url));
                return link;
              }),
            ),
          )
        : null,
      h(
        "p",
        { class: "about muted" },
        `村全体: ${state.totals.buildings} 棟 / ${formatGold(state.wallet.gold)} G`,
      ),
    );
  }

  // ------------------------------------------------------------------ utils

  private async applySize(width: number, height: number): Promise<void> {
    await this.run(async () => {
      const next = await api.updateSettings({
        window_width: width,
        window_height: height,
      } as unknown as Partial<PublicSettings>);
      this.hooks.toast("ウィンドウの大きさを変更しました");
      this.commit(next);
    });
  }

  private async updateSetting(key: string, value: string | boolean): Promise<void> {
    await this.run(async () => {
      const next = await api.updateSettings({ [key]: value });
      this.hooks.toast("設定を保存しました");
      this.commit(next);
    });
  }

  private async loadRepos(force: boolean): Promise<void> {
    this.repoError = null;
    this.repos = null;
    this.render();
    try {
      this.repos = await api.listRepositories(this.includePrivate, force);
    } catch (error) {
      this.repoError = api.errorMessage(error);
    }
    this.render();
  }

  private async run(task: () => Promise<void>): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.root.classList.add("busy");
    try {
      await task();
    } catch (error) {
      this.hooks.toast(api.errorMessage(error), "error");
    } finally {
      this.busy = false;
      this.root.classList.remove("busy");
    }
  }

  /** Applies a state returned by an action to the strip and this panel. */
  private commit(next: VillageState): void {
    this.hooks.applyState(next);
    this.applyState(next);
  }

  /** Repaints after a sync or tick without refetching the repository list. */
  applyState(state: VillageState): void {
    this.state = state;
    if (!this.kind) return;
    if (this.kind === "building" && this.building) {
      const live = state.buildings.find((entry) => entry.repositoryId === this.building?.repositoryId);
      if (live) this.building = live;
    }
    // 5秒ごとの自動更新で入力中のフィールドが作り直され、打ちかけの
    // トークンが消えるのを防ぐ。フォーカスが外れた次の更新で描き直す。
    if (this.isEditing()) return;
    const nextSignature = panelSignature(this.kind, state, this.building, this.setup);
    if (nextSignature === this.signature) return;
    this.signature = nextSignature;
    this.render();
  }

  private isEditing(): boolean {
    const el = document.activeElement;
    if (!(el instanceof HTMLElement) || !this.body.contains(el)) return false;
    return (
      el instanceof HTMLInputElement ||
      el instanceof HTMLTextAreaElement ||
      el instanceof HTMLSelectElement ||
      el.isContentEditable
    );
  }
}


