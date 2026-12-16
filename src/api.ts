import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';

import type {
  Account,
  AgentJob,
  LocalGitRepo,
  AgentTool,
  AgentToolPreview,
  AgentToolTest,
  BuildingKind,
  ClaimResult,
  DailyBonus,
  PublicSettings,
  RepoOption,
  SetupStatus,
  PublicSnapshot,
  Snapshot,
  Story,
  ExpeditionState,
  SyncReport,
  TokenReport,
  VillageState,
} from './types';

export const getState = () => invoke<VillageState>('get_state');
export const setupStatus = () => invoke<SetupStatus>('setup_status');
export const saveToken = (token: string) => invoke<VillageState>('save_token', { token });
export const checkTokenPermissions = () => invoke<TokenReport | null>('check_token_permissions');
export const clearToken = () => invoke<void>('clear_token');
export const switchAccount = (login: string) => invoke<void>('switch_account', { login });
export const deleteLocalData = () => invoke<void>('delete_local_data');
export const listRepositories = (includePrivate: boolean, refresh: boolean) =>
  invoke<RepoOption[]>('list_repositories', { includePrivate, refresh });
export const setRepositorySelection = (ids: number[]) =>
  invoke<void>('set_repository_selection', { ids });
export const syncNow = () => invoke<SyncReport>('sync_now');
export const setPanelOpen = (open: boolean) => invoke<void>('set_panel_open', { open });
export const setWindowHeight = (height: number) =>
  invoke<void>('set_window_height', { height });
export const updateSettings = (patch: Partial<PublicSettings>) =>
  invoke<VillageState>('update_settings', { patch });
export const backupNow = () => invoke<string | null>('backup_now');
export const exportCommitsCsv = () => invoke<string>('export_commits_csv');
export const scanLocalRepositories = () => invoke<LocalGitRepo[]>('scan_local_repositories');
export const setDemoMode = (enabled: boolean) =>
  invoke<void>('set_demo_mode', { enabled });
export const upgradeFacility = (id: string) => invoke<VillageState>('upgrade_facility', { id });
export const buyLand = () => invoke<VillageState>('buy_land');
export const collectSeasonal = () => invoke<VillageState>('collect_seasonal');

export const addLocalRepo = (path: string, repositoryId: number | null) =>
  invoke<VillageState['localRepos']>('add_local_repo', { path, repositoryId });
export const removeLocalRepo = (id: number) =>
  invoke<VillageState['localRepos']>('remove_local_repo', { id });
export const setLocalRepoEnabled = (id: number, enabled: boolean) =>
  invoke<VillageState['localRepos']>('set_local_repo_enabled', { id, enabled });
export const setLocalRepoRepository = (id: number, repositoryId: number | null) =>
  invoke<VillageState['localRepos']>('set_local_repo_repository', { id, repositoryId });
export const pollLocalRepos = () => invoke<number>('poll_local_repos');

export const prestige = () => invoke<VillageState>('prestige');

export const createVillage = (name: string) => invoke<VillageState>('create_village', { name });

export const renameVillage = (id: number, name: string) =>
  invoke<VillageState>('rename_village', { id, name });

export const deleteVillage = (id: number) => invoke<VillageState>('delete_village', { id });

export const setActiveVillage = (id: number) =>
  invoke<VillageState>('set_active_village', { id });

export const setVillageSpecialization = (value: string) =>
  invoke<VillageState>('set_village_specialization', { value });

export const setVillageRepositories = (id: number, repositoryIds: number[]) =>
  invoke<VillageState>('set_village_repositories', { id, repositoryIds });

/// Spends expedition materials at the local trade post.
export const tradeOffer = (offer: string) => invoke<VillageState>('trade_offer', { offer });
/// Welcomes a village from a pasted public snapshot (no network fetch).
export const visitVillage = (json: string) => invoke<VillageState>('visit_village', { json });

export const buyDecoration = (id: string) => invoke<VillageState>('buy_decoration', { id });
export const claimDailyBonus = () => invoke<DailyBonus>('claim_daily_bonus');
export const claimQuest = (id: string) => invoke<VillageState>('claim_quest', { id });
/// Claims an active village event. The reward is paid once; the caller
/// refreshes the state afterwards.
export const claimEvent = (id: number) => invoke<ClaimResult>('claim_event', { id });
export const setScenery = (timeOfDay: string, season: string, weather: string) =>
  invoke<VillageState>('set_scenery', { timeOfDay, season, weather });

export const setBackfillDays = (days: number) =>
  invoke<VillageState>('set_backfill_days', { days });
export const backfillHistory = (days: number) =>
  invoke<VillageState>('backfill_history', { days });

export const setBalancePreset = (preset: string) =>
  invoke<VillageState>('set_balance_preset', { preset });
export const setBuildingKind = (repositoryId: number, kind: BuildingKind | null) =>
  invoke<VillageState>('set_building_kind', { repositoryId, kind });
export const evolveBuilding = (repositoryId: number, tier: number, branch: string) =>
  invoke<VillageState>('evolve_building', { repositoryId, tier, branch });
export const movePlacement = (kind: 'building' | 'decoration', refId: string, x: number) =>
  invoke<VillageState>('move_placement', { kind, refId, x });
export const resetPlacements = () => invoke<VillageState>('reset_placements');
export const dismissNewRepositories = () =>
  invoke<VillageState>('dismiss_new_repositories');
export const adoptNewRepositories = (ids: number[]) =>
  invoke<VillageState>('adopt_new_repositories', { ids });
export const growthHistory = (days?: number) =>
  invoke<Snapshot[]>('growth_history', { days: days ?? null });
export const storyList = () => invoke<Story[]>('story_list');
export const expeditionState = () => invoke<ExpeditionState>('expedition_state');
export const expeditionStart = (party: number[], destination: string, policy: string, gear: string[]) =>
  invoke<void>('expedition_start', { party, destination, policy, gear });
export const expeditionBuyGear = (item: string) => invoke<void>('expedition_buy_gear', { item });
export const publicSnapshot = () => invoke<PublicSnapshot>('public_snapshot');
export const savePublicSnapshot = () => invoke<string>('save_public_snapshot');
export const saveVillageImage = (dataBase64: string) =>
  invoke<string>('save_village_image', { dataBase64 });
export const publicSettings = () => invoke<PublicSettings>('public_settings');
export const activeAccount = () => invoke<Account | null>('active_account_view');
export const showWindow = () => invoke<void>('show_window');
export const hideWindow = () => getCurrentWindow().hide();
export const startDragging = () => getCurrentWindow().startDragging();

export function onEvent<T>(name: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(name, (event) => handler(event.payload));
}

export function errorMessage(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  if (error && typeof error === 'object' && 'message' in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === 'string') return message;
  }
  return '不明なエラーが発生しました';
}

export async function openExternal(url: string): Promise<void> {
  const { openUrl } = await import('@tauri-apps/plugin-opener');
  await openUrl(url);
}

export const addAgent = (name: string, status: string, repositoryId: number | null, job: AgentJob) =>
  invoke<VillageState>('add_agent', { name, status, repositoryId, job });

export const updateAgent = (id: number, status: string) =>
  invoke<VillageState>('update_agent', { id, status });

export const removeAgent = (id: number) => invoke<VillageState>('remove_agent', { id });

export const setAgentJob = (id: number, job: AgentJob) =>
  invoke<VillageState>('set_agent_job', { id, job });

export const renameAgent = (id: number, name: string) =>
  invoke<VillageState>('rename_agent', { id, name });

export const returnAgent = (id: number) => invoke<VillageState>('return_agent', { id });

/** AI tools and hook setup. */
export const agentTools = () => invoke<AgentTool[]>('agent_tools');
export const previewAgentTool = (tool: string) =>
  invoke<AgentToolPreview>('preview_agent_tool', { tool });
export const applyAgentTool = (tool: string) =>
  invoke<AgentTool[]>('apply_agent_tool', { tool });
export const revertAgentTool = (tool: string) =>
  invoke<AgentTool[]>('revert_agent_tool', { tool });
export const testAgentTool = () => invoke<AgentToolTest>('test_agent_tool');

export const api = {
  getState,
  setupStatus,
  saveToken,
  checkTokenPermissions,
  claimDailyBonus,
  claimQuest,
  claimEvent,
  setScenery,
  setBackfillDays,
  backfillHistory,
  setBalancePreset,
  setBuildingKind,
  evolveBuilding,
  collectSeasonal,
  addLocalRepo,
  removeLocalRepo,
  setLocalRepoEnabled,
  setLocalRepoRepository,
  pollLocalRepos,
  movePlacement,
  resetPlacements,
  dismissNewRepositories,
  adoptNewRepositories,
  addAgent,
  updateAgent,
  removeAgent,
  agentTools,
  previewAgentTool,
  applyAgentTool,
  revertAgentTool,
  testAgentTool,
  growthHistory,
  storyList,
  expeditionState,
  expeditionStart,
  expeditionBuyGear,
  publicSnapshot,
  savePublicSnapshot,
  saveVillageImage,
  clearToken,
  switchAccount,
  deleteLocalData,
  listRepositories,
  setRepositorySelection,
  syncNow,
  setPanelOpen,
  setWindowHeight,
  updateSettings,
  backupNow,
  exportCommitsCsv,
  scanLocalRepositories,
  openExternal,
  setDemoMode,
  buyDecoration,
  prestige,
  upgradeFacility,
  buyLand,
  createVillage,
  renameVillage,
  deleteVillage,
  setActiveVillage,
  setVillageSpecialization,
  setVillageRepositories,
  tradeOffer,
  visitVillage,
  publicSettings,
  activeAccount,
  showWindow,
  hideWindow,
  startDragging,
  errorMessage,
  onEvent,
};
