import { useSyncExternalStore } from "react";
import {
  matchPluginFile,
  pluginFileMatchRank,
} from "@plugin-protocol/plugins/contributions/plugin-file-match";
import type { PluginPanelContribution } from "@plugin-protocol/plugins/contributions/plugin-panel-contribution";
import {
  setBrowserExtensionActions,
  type BrowserExtensionAction,
} from "@/shared/lib/plugin_browser_actions";
import type { MistyToolContribution, MistyTuiPanelContribution } from "./misty_manifest";
import type { Installation } from "./library";
import type { Release } from "./manifest";

type PluginCustomEditorContribution = Release["manifest"]["contributes"]["customEditors"][number];

export type PluginPanelEntry =
  | {
      panelKey: string;
      pluginKey: string;
      pluginName: string;
      id: string;
      title: string;
      ui: "html" | "components";
      entry: string;
      whenHidden: "close" | "keep";
      assets: Record<string, string>;
    }
  | {
      panelKey: string;
      pluginKey: string;
      pluginName: string;
      id: string;
      title: string;
      ui: "tui";
      placement: "popup" | "split" | "tab";
      command: string[];
      hostPluginName?: string;
    };

export type PluginCustomEditorEntry = {
  editorKey: string;
  pluginKey: string;
  pluginName: string;
  contribution: PluginCustomEditorContribution;
  priority: "default" | "option";
  contentKind: "text" | "bytes";
  frame: "any" | "isolated";
  sdkRoom: boolean;
  assets: Record<string, string>;
};

export type PluginToolEntry = {
  pluginKey: string;
  pluginId: string;
  tool: MistyToolContribution;
};

const BUILTIN_OPTION_ONLY_EXTS = [
  ".json",
  ".ts",
  ".tsx",
  ".js",
  ".jsx",
  ".md",
  ".markdown",
  ".csv",
  ".tsv",
  ".yaml",
  ".yml",
  ".env",
  ".lock",
];

function isBuiltinOptionOnlyFile(path: string): boolean {
  const lower = path.split(/[/\\]/).pop()?.toLowerCase() ?? "";
  if (lower.startsWith(".env")) return true;
  // Multi-segment suffixes like .arch.json or .excalidraw.json may open by default.
  const dotCount = (lower.match(/\./g) ?? []).length;
  if (dotCount > 1) return false;
  return BUILTIN_OPTION_ONLY_EXTS.some((ext) => lower.endsWith(ext));
}

type SurfaceState = {
  panels: readonly PluginPanelEntry[];
  customEditors: readonly PluginCustomEditorEntry[];
  tools: readonly PluginToolEntry[];
};

const EMPTY_STATE: SurfaceState = { panels: [], customEditors: [], tools: [] };
let current: SurfaceState = EMPTY_STATE;
const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function registerPluginSurfaces(installed: readonly Installation[]): () => void {
  const panels: PluginPanelEntry[] = [];
  const customEditors: PluginCustomEditorEntry[] = [];
  const tools: PluginToolEntry[] = [];
  const browserActions: BrowserExtensionAction[] = [];

  for (const row of installed) {
    if (!row.enabled || row.release.unsupported.length) continue;
    const { release } = row;
    const m = release.manifest;

    for (const panel of m.contributes.panels as PluginPanelContribution[]) {
      panels.push({
        panelKey: `${release.key}:${panel.id}`,
        pluginKey: release.key,
        pluginName: m.name,
        id: panel.id,
        title: panel.title,
        ui: panel.ui ?? "html",
        entry: panel.entry,
        whenHidden: panel.whenHidden ?? "close",
        assets: release.assets,
      });
    }

    for (const tui of release.tuiPanels as MistyTuiPanelContribution[]) {
      panels.push({
        panelKey: `${release.key}:tui:${tui.id}`,
        pluginKey: release.key,
        pluginName: m.name,
        id: tui.id,
        title: tui.title,
        ui: "tui",
        placement: tui.placement ?? "popup",
        command: tui.command,
      });
    }

    for (const editor of m.contributes.customEditors as PluginCustomEditorContribution[]) {
      customEditors.push({
        editorKey: `${release.key}:${editor.id}`,
        pluginKey: release.key,
        pluginName: m.name,
        contribution: editor,
        priority: editor.priority ?? "default",
        contentKind: editor.contentKind ?? "text",
        frame: editor.frame ?? "any",
        sdkRoom: release.sdkRoomEditorIds.includes(editor.id),
        assets: release.assets,
      });
    }

    for (const tool of release.declaredTools) {
      tools.push({ pluginKey: release.key, pluginId: m.id, tool });
    }

    for (const action of release.browserActions) {
      browserActions.push({
        actionKey: `${release.key}:browser:${action.id}`,
        panelKey: `${release.key}:browser:${action.id}`,
        pluginKey: release.key,
        pluginName: m.name,
        id: action.id,
        title: action.title,
        icon: action.icon,
        ui: action.ui,
        entry: action.popup,
        assets: release.assets,
      });
    }
  }

  const next: SurfaceState = { panels, customEditors, tools };
  current = next;
  setBrowserExtensionActions(browserActions);
  emit();
  return () => {
    if (current === next) {
      current = EMPTY_STATE;
      setBrowserExtensionActions([]);
      emit();
    }
  };
}

export function findPluginCustomEditor(path: string): PluginCustomEditorEntry | undefined {
  let best: PluginCustomEditorEntry | undefined;
  let bestRank = 0;
  for (const entry of current.customEditors) {
    const score = pluginFileMatchRank(matchPluginFile(path, entry.contribution));
    if (score > bestRank) {
      bestRank = score;
      best = entry;
    }
  }
  if (!best) return undefined;
  if (isBuiltinOptionOnlyFile(path) && best.priority === "default") {
    return { ...best, priority: "option" };
  }
  return best;
}

export function usePluginPanels(): readonly PluginPanelEntry[] {
  return useSyncExternalStore(
    subscribe,
    () => current.panels,
    () => EMPTY_STATE.panels,
  );
}

export function usePluginCustomEditors(): readonly PluginCustomEditorEntry[] {
  return useSyncExternalStore(
    subscribe,
    () => current.customEditors,
    () => EMPTY_STATE.customEditors,
  );
}

export function usePluginCustomEditor(path: string): PluginCustomEditorEntry | undefined {
  const editors = usePluginCustomEditors();
  void editors;
  return findPluginCustomEditor(path);
}

export function usePluginTools(): readonly PluginToolEntry[] {
  return useSyncExternalStore(
    subscribe,
    () => current.tools,
    () => EMPTY_STATE.tools,
  );
}
