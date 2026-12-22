import { create } from "zustand";
import type {
  PluginHostServices,
  PluginProjectRow,
  PluginWorkspaceContext,
  PluginWorkspaceRow,
} from "./types";

export interface PluginWorkspaceBridge {
  readWorkspaceContext(workspaceId?: string): Promise<PluginWorkspaceContext | null>;
  listWorkspaces(includeStatus: boolean): Promise<{
    workspaces: PluginWorkspaceRow[];
    truncated: boolean;
    statusTruncated?: boolean;
  }>;
  listProjects(): Promise<{ projects: PluginProjectRow[]; truncated: boolean }>;
  openWorkspace(workspaceId: string): Promise<boolean>;
  renameWorkspace(workspaceId: string, name: string): Promise<string>;
  createWorkspace(
    input: Parameters<PluginHostServices["createWorkspace"]>[0],
  ): Promise<{ workspaceId: string; terminalId?: string }>;
  setProjectHidden?(
    projectId: string,
    hostId: string | undefined,
    hidden: boolean,
  ): Promise<{ hostId: string; hidden: boolean }>;
  openEditorFile(workspaceId: string, path: string): Promise<boolean>;
  focusTerminal(terminalId: string): Promise<boolean>;
}

let currentBridge: PluginWorkspaceBridge | null = null;

export function registerPluginWorkspaceBridge(bridge: PluginWorkspaceBridge): () => void {
  currentBridge = bridge;
  return () => {
    if (currentBridge === bridge) currentBridge = null;
  };
}

export function getPluginWorkspaceBridge(): PluginWorkspaceBridge | null {
  return currentBridge;
}

export interface PluginAppearanceState {
  raw: { app: string; terminal: string; mode: "dark" | "light" };
  appColors?: Record<string, string>;
  terminalColors?: Record<string, string>;
  themeId?: string;
  setAppearance(next: {
    raw: { app: string; terminal: string; mode: "dark" | "light" };
    appColors?: Record<string, string>;
    terminalColors?: Record<string, string>;
    themeId?: string;
  }): void;
  reset(): void;
}

const INITIAL_RAW: PluginAppearanceState["raw"] = { app: "", terminal: "", mode: "dark" };

export const usePluginAppearanceStore = create<PluginAppearanceState>((set) => ({
  raw: INITIAL_RAW,
  appColors: undefined,
  terminalColors: undefined,
  themeId: undefined,
  setAppearance: (next) => set(next),
  reset: () =>
    set({
      raw: INITIAL_RAW,
      appColors: undefined,
      terminalColors: undefined,
      themeId: undefined,
    }),
}));
