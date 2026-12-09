import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type SessionStatus = "closed" | "working" | "waiting" | "runningUnknown";
export type ResumeStrategy = "last" | "continue" | "new";
export type Shell = "powershell" | "pwsh";

export interface Rect { left: number; top: number; right: number; bottom: number }

export interface Monitor {
  id: string; name: string; gdiName: string; rect: Rect; work: Rect; dpi: number; primary: boolean;
}

export interface Project {
  id: string; title: string; path: string; enabled: boolean; color: string | null;
  profileId: string; extraArgs: string[]; resume: ResumeStrategy;
  status: SessionStatus; windowOpen: boolean; lastSessionId: string | null;
  hasLayout: boolean; placement: Rect | null; problem: string | null;
  sharedWindowWith: string | null;
}

export interface Profile {
  id: string; name: string; claudeExe: string; configDir: string; extraArgs: string[]; shell: Shell;
  problem?: string | null;
}

export interface Settings {
  defaultProfileId: string | null; pollIntervalSecs: number; loginMinDelaySecs: number;
  loginMaxWaitSecs: number; autoRestoreDelaySecs: number | null; switcherHotkey: string;
  notifyWaiting: boolean; autostart: boolean;
}

export interface AppStateView {
  projects: Project[]; profiles: Profile[]; settings: Settings; warnings: string[];
  wtPersistedLayout: string[]; restoreRunning: boolean; hotkeyError: string | null;
  dataDir: string; monitors: Monitor[];
}

export type ItemOutcome = { kind: "restored" } | { kind: "alreadyRunning" } | { kind: "failed"; reason: string };
export interface Progress { index: number; total: number; projectId: string; title: string; outcome: ItemOutcome | null }
export interface Summary {
  restored: number; alreadyRunning: number; skipped: number; cancelled: boolean;
  failed: { projectId: string; title: string; reason: string }[];
}
export interface AddResult { added: string[]; duplicates: string[]; errors: string[] }
export interface OpenSessionItem { path: string; profileId: string; sessionId: string; registered: boolean }
export interface HistoryItem { path: string; lastUsedMs: number; sessionCount: number; registered: boolean }
export type LaunchResult = "launched" | "focused" | "alreadyRunning";

export interface ProjectUpdate {
  title?: string; path?: string; color?: string; clearColor?: boolean; profileId?: string;
  extraArgs?: string[]; resume?: ResumeStrategy; enabled?: boolean;
}

export const api = {
  getState: () => invoke<AppStateView>("get_state"),
  pickFolders: () => invoke<string[]>("pick_folders"),
  addProjects: (paths: string[]) => invoke<AddResult>("add_projects", { paths }),
  updateProject: (id: string, update: ProjectUpdate) => invoke<void>("update_project", { id, update }),
  removeProject: (id: string) => invoke<void>("remove_project", { id }),
  setEnabled: (id: string, enabled: boolean) => invoke<void>("set_enabled", { id, enabled }),
  moveProject: (id: string, index: number) => invoke<void>("move_project", { id, index }),
  launch: (id: string, forceNew = false) => invoke<LaunchResult>("launch_project", { id, forceNew }),
  focus: (id: string) => invoke<void>("focus_project", { id }),
  reposition: (id: string) => invoke<void>("reposition_project", { id }),
  repositionAll: () => invoke<[number, number]>("reposition_all"),
  saveLayoutNow: () => invoke<number>("save_layout_now"),
  linkWindow: (id: string) => invoke<void>("link_window", { id }),
  startRestore: () => invoke<boolean>("start_restore"),
  cancelRestore: () => invoke<void>("cancel_restore"),
  restorePrompt: () => invoke<number | null>("restore_prompt"),
  dismissRestorePrompt: () => invoke<void>("dismiss_restore_prompt"),
  listOpenSessions: () => invoke<OpenSessionItem[]>("list_open_sessions"),
  listHistory: (profileId: string) => invoke<HistoryItem[]>("list_history", { profileId }),
  importProjects: (items: { path: string; profileId: string; sessionId?: string }[]) =>
    invoke<AddResult>("import_projects", { items }),
  updateSettings: (settings: Settings) => invoke<void>("update_settings", { settings }),
  upsertProfile: (profile: Profile) => invoke<void>("upsert_profile", { profile }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  dismissWarning: (text: string) => invoke<void>("dismiss_warning", { text }),
  hideSwitcher: () => invoke<void>("hide_switcher"),
  switchTo: (id: string) => invoke<LaunchResult>("switch_to", { id }),
};

export function onStateChanged(cb: () => void): Promise<UnlistenFn> {
  return listen("state-changed", () => cb());
}

export const statusLabel: Record<SessionStatus, string> = {
  closed: "Chiusa",
  working: "In lavorazione",
  waiting: "In attesa",
  runningUnknown: "In esecuzione (stato sconosciuto)",
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}

/** Palette offered for tab colours. */
export const TAB_COLORS = ["#E5534B", "#D4762C", "#C9A227", "#3F9E5A", "#2F8F9D", "#3D6FD8", "#7C5BD6", "#C2509B"];
