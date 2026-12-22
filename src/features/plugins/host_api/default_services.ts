import { notify } from "@misty/ui";
import {
  browserColorProbe,
  safePluginThemeTokens,
  type ColorProbe,
} from "@plugin-protocol/appearance/plugin-theme-tokens";
import { hexToRgb } from "@plugin-protocol/color/rgba-contrast";
import { parsePluginTerminalThemeArtifact } from "@plugin-protocol/plugins/artifacts/plugin-terminal-theme-artifact";
import { parsePluginAppThemeArtifact } from "@plugin-protocol/plugins/artifacts/plugin-theme-artifact";
import { resolvePluginEditorTypography } from "@plugin-protocol/plugins/workers/plugin-host-api-editor-typography";
import type { PluginJsonValue } from "@plugin-protocol/plugins/workers/plugin-host-api";
import {
  terminalAPI,
  usePersonalAgentsStore,
  useTerminalLive,
  type TerminalAgentId,
} from "@/features/agents";
import { commandRegistry } from "@/features/commands";
import {
  readPluginLibrarySettings,
  writePluginLibrarySettings,
  type PluginSettingValue,
} from "@/features/plugins/library";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { confirmAction } from "@/shared/lib/confirm_action";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { invoke } from "@/shared/platform/native_invoke";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { emitPluginHostEvent } from "./panel_handlers";
import { getPluginWorkspaceBridge, usePluginAppearanceStore } from "./runtime_bridge";
import type {
  PluginAgentRow,
  PluginAgentSessionRow,
  PluginHostServices,
  PluginProjectRow,
  PluginWorkspaceRow,
} from "./types";

const STORAGE_PREFIX = "misty.plugin.storage.v1:";
const SETTINGS_PREFIX = "misty.plugin.settings.v1:";
const HIDDEN_PROJECTS_KEY = "misty.plugin.hidden-projects.v1";

export interface PluginHostServiceOptions {
  scope?: string;
  libraryScope?: string;
  workspaceId?: string;
  spaceId?: string | null;
}

const colorProbe: ColorProbe = (value) =>
  /^#(?:[a-f\d]{3}|[a-f\d]{6})$/i.test(value)
    ? hexToRgb(value)
    : typeof CSS !== "undefined" && typeof CSS.supports === "function"
      ? browserColorProbe(value)
      : null;

function readJsonRecord(key: string): Record<string, PluginJsonValue> {
  if (typeof localStorage === "undefined") return {};
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed)
      ? (parsed as Record<string, PluginJsonValue>)
      : {};
  } catch {
    return {};
  }
}

function writeJsonRecord(key: string, value: Record<string, PluginJsonValue>): void {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Storage quota or private mode failures surface through handlers when needed.
  }
}

function toBase64Chunked(data: string | Uint8Array): string {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, Math.min(i + chunkSize, bytes.length));
    let part = "";
    for (let j = 0; j < slice.length; j += 1) {
      part += String.fromCharCode(slice[j]!);
    }
    binary += part;
  }
  return btoa(binary);
}

async function sha256Hex(input: string): Promise<string> {
  const data = new TextEncoder().encode(input);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

function liveTerminalEntries() {
  return typeof useTerminalLive?.getState === "function" ? useTerminalLive.getState().byId : {};
}

export function createDefaultHostServices(
  options: PluginHostServiceOptions = {},
): PluginHostServices {
  const terminalScope = options.scope ?? "";
  const libraryScope = options.libraryScope ?? "";

  return {
    confirm: (message) => confirmAction(message),
    notify: (title, body) => {
      notify({ message: body ? `${title}: ${body}` : title });
    },
    openExternal: (url) => openExternalLink(url),
    async saveAs(suggestedName, data) {
      if (hasTauriInternals()) {
        const saved = await invoke<boolean>("ext_files_save_as", {
          suggestedName,
          dataBase64: toBase64Chunked(data),
        });
        return saved ? "saved" : "cancelled";
      }
      if (typeof document !== "undefined" && typeof URL !== "undefined" && URL.createObjectURL) {
        const blobPart: BlobPart =
          typeof data === "string"
            ? data
            : new Uint8Array(data.buffer, data.byteOffset, data.byteLength).slice();
        const blob = new Blob([blobPart]);
        const url = URL.createObjectURL(blob);
        const anchor = document.createElement("a");
        anchor.href = url;
        anchor.download = suggestedName || "download";
        anchor.click();
        URL.revokeObjectURL(url);
        return "saved";
      }
      return "cancelled";
    },

    storageRead: (installId) => readJsonRecord(`${STORAGE_PREFIX}${installId}`),
    storageWrite: (installId, next) => writeJsonRecord(`${STORAGE_PREFIX}${installId}`, next),
    settingsRead: (installId) => {
      const local = readJsonRecord(`${SETTINGS_PREFIX}${installId}`);
      if (!libraryScope) return local;
      return { ...local, ...readPluginLibrarySettings(libraryScope, installId) };
    },
    settingsWrite: (installId, next) => {
      writeJsonRecord(`${SETTINGS_PREFIX}${installId}`, next);
      if (!libraryScope) return;
      const primitives: Record<string, PluginSettingValue> = {};
      for (const [k, v] of Object.entries(next)) {
        if (typeof v === "string" || typeof v === "number" || typeof v === "boolean") {
          primitives[k] = v;
        }
      }
      void writePluginLibrarySettings(libraryScope, installId, primitives).catch(() => undefined);
    },

    async secretGet(installId, key) {
      if (!hasTauriInternals()) return { value: null, protection: "unavailable" };
      const res = await invoke<{ value: string | null; protection: "os-keyring" | "unavailable" }>(
        "ext_secret_get",
        { installId, key },
      );
      return { value: res.value ?? null, protection: res.protection ?? "unavailable" };
    },
    async secretSet(installId, key, value) {
      if (!hasTauriInternals()) return { protection: "unavailable" };
      const res = await invoke<{ protection: "os-keyring" | "unavailable" }>("ext_secret_set", {
        installId,
        key,
        value,
      });
      return { protection: res.protection ?? "os-keyring" };
    },
    async secretDelete(installId, key) {
      if (!hasTauriInternals()) return;
      await invoke("ext_secret_delete", { installId, key });
    },
    async secretProtection(installId) {
      if (!hasTauriInternals()) return "unavailable";
      try {
        const res = await invoke<{ protection?: "os-keyring" | "unavailable" }>("ext_secret_get", {
          installId,
          key: "__protection_probe__",
        });
        return res.protection === "os-keyring" ? "os-keyring" : "unavailable";
      } catch {
        return "unavailable";
      }
    },

    readEditorTypography() {
      return resolvePluginEditorTypography({}, 0);
    },
    async readAppearance() {
      const revision = await sha256Hex(JSON.stringify(usePluginAppearanceStore.getState().raw));
      return { revision };
    },
    async applyAppearance({ installId, expectedRevision, app, terminal }) {
      const store = usePluginAppearanceStore.getState();
      const current = await sha256Hex(JSON.stringify(store.raw));
      if (current !== expectedRevision) {
        return { ok: false, code: "conflict", error: "Appearance revision mismatch." };
      }
      let mode: "dark" | "light" =
        typeof document !== "undefined" && document.documentElement.dataset.theme === "light"
          ? "light"
          : "dark";
      let appColors: Record<string, string> | undefined;
      let terminalColors: Record<string, string> | undefined;
      try {
        if (app.trim()) {
          const parsed = parsePluginAppThemeArtifact(app, "strict");
          const safe = safePluginThemeTokens(parsed.tokens, parsed.base, {}, colorProbe);
          if (!safe["--foreground"] || !safe["--background"]) {
            return {
              ok: false,
              code: "action_failed",
              error: "Theme requires valid foreground and background tokens.",
            };
          }
          appColors = safe;
          mode = parsed.base === "light" ? "light" : "dark";
        }
        if (terminal.trim()) {
          const parsedTerm = parsePluginTerminalThemeArtifact(terminal, "strict");
          terminalColors = { ...parsedTerm.terminal };
          if (!appColors) mode = parsedTerm.mode === "light" ? "light" : "dark";
        }
      } catch (error) {
        return {
          ok: false,
          code: "action_failed",
          error: error instanceof Error ? error.message : "Invalid theme payload.",
        };
      }
      const nextRaw = { app, terminal, mode };
      const themeId = `plugin:${installId}` as const;
      store.setAppearance({ raw: nextRaw, appColors, terminalColors, themeId });
      const revision = await sha256Hex(JSON.stringify(nextRaw));
      emitPluginHostEvent("theme.changed", { themeId, mode, revision });
      return { ok: true, revision, themeId, mode, delivery: "published" };
    },

    async invokePluginWorker(installId, name, input) {
      if (!hasTauriInternals()) {
        throw new Error(`Plugin worker '${installId}' is unavailable outside desktop.`);
      }
      const raw = await invoke<string>("host_plugin_invoke", {
        name: installId,
        method: name,
        paramsJson: JSON.stringify(input ?? null),
      });
      return JSON.parse(raw || "null") as PluginJsonValue;
    },

    async runCommandAction(action) {
      if (invokeShortcutCommand(action)) return true;
      const match = commandRegistry.getSnapshot().find((cmd) => cmd.id === action);
      if (!match) return false;
      await match.run();
      return true;
    },

    async readWorkspaceContext() {
      const bridge = getPluginWorkspaceBridge();
      if (bridge) return bridge.readWorkspaceContext(options.workspaceId);
      const terminals =
        hasTauriInternals() && typeof terminalAPI.list === "function"
          ? (await terminalAPI.list().catch(() => [])).slice(0, 50).map((t) => ({
              id: t.id,
              ...(t.title ? { title: t.title } : {}),
            }))
          : [];
      return {
        workspaceId: options.workspaceId ?? "worktree:default",
        branch: "main",
        displayName: options.workspaceId ?? "Workspace",
        terminals,
      };
    },

    async listWorkspaces(includeStatus) {
      const bridge = getPluginWorkspaceBridge();
      if (bridge) return bridge.listWorkspaces(includeStatus);
      const workspaces: PluginWorkspaceRow[] = [];
      return { workspaces, truncated: false };
    },

    async listProjects() {
      const bridge = getPluginWorkspaceBridge();
      if (bridge) return bridge.listProjects();
      const hidden = readJsonRecord(HIDDEN_PROJECTS_KEY);
      const projects: PluginProjectRow[] = Object.entries(hidden).map(([id, isHidden]) => ({
        id,
        name: id,
        kind: "git",
        hostId: "local",
        path: id,
        hidden: Boolean(isHidden),
      }));
      return { projects, truncated: false };
    },

    async openWorkspace(workspaceId) {
      const bridge = getPluginWorkspaceBridge();
      if (bridge) return bridge.openWorkspace(workspaceId);
      requestOpenRoute(`/work?workspace=${encodeURIComponent(workspaceId)}`);
      return true;
    },
    async renameWorkspace(workspaceId, name) {
      const bridge = getPluginWorkspaceBridge();
      const result = bridge ? await bridge.renameWorkspace(workspaceId, name) : name;
      emitPluginHostEvent("workspace.changed", { workspaceId, action: "renamed", name: result });
      return result;
    },
    async createWorkspace(input) {
      const bridge = getPluginWorkspaceBridge();
      const created = bridge
        ? await bridge.createWorkspace(input)
        : {
            workspaceId: `worktree:${input.projectId}:${(input.name || "worktree").toLowerCase().replace(/[^a-z0-9-]+/g, "-")}`,
          };
      emitPluginHostEvent("workspace.changed", {
        workspaceId: created.workspaceId,
        action: "created",
      });
      return created;
    },
    async setProjectHidden(projectId, hostId, hidden) {
      const bridge = getPluginWorkspaceBridge();
      if (bridge?.setProjectHidden) {
        return bridge.setProjectHidden(projectId, hostId, hidden);
      }
      const map = readJsonRecord(HIDDEN_PROJECTS_KEY);
      map[projectId] = hidden;
      writeJsonRecord(HIDDEN_PROJECTS_KEY, map);
      return { hostId: hostId || "local", hidden };
    },
    async openEditorFile(workspaceId, path) {
      const bridge = getPluginWorkspaceBridge();
      if (bridge) return bridge.openEditorFile(workspaceId, path);
      return false;
    },

    async listTerminals(workspaceId) {
      const rows =
        hasTauriInternals() && typeof terminalAPI.list === "function"
          ? await terminalAPI.list().catch(() => [])
          : [];
      const matching = workspaceId
        ? rows.filter((t) => t.folder === workspaceId || t.id === workspaceId)
        : rows;
      const selected = matching.length > 0 ? matching : rows;
      return {
        terminals: selected.slice(0, 50).map((t) => ({
          id: t.id,
          ...(t.title ? { title: t.title } : {}),
        })),
        truncated: selected.length > 50,
      };
    },
    async createTerminal({ workspaceId, title, command }) {
      const terminalId = `mode-terminal-plugin-${crypto.randomUUID()}`;
      if (hasTauriInternals()) {
        await terminalAPI.open(terminalId, workspaceId, 120, 36, false, false, terminalScope);
        if (title) await terminalAPI.label(terminalScope, terminalId, title).catch(() => undefined);
        if (command) await terminalAPI.write(terminalId, `${command}\n`);
      }
      emitPluginHostEvent("terminal.changed", { terminalId, action: "created" });
      return { terminalId };
    },
    async sendTerminalText(terminalId, text, enter) {
      if (hasTauriInternals()) {
        await terminalAPI.write(terminalId, enter ? `${text}\n` : text);
      }
      return true;
    },
    async readTerminal(terminalId, maxLines) {
      if (hasTauriInternals()) {
        const text = await terminalAPI.scrollback(terminalScope, terminalId).catch(() => "");
        const all = text ? text.split(/\r?\n/) : [];
        const sliced = all.slice(-maxLines);
        return { lines: sliced, truncated: all.length > sliced.length };
      }
      return { lines: [], truncated: false };
    },
    async focusTerminal(terminalId) {
      const bridge = getPluginWorkspaceBridge();
      if (bridge) return bridge.focusTerminal(terminalId);
      requestOpenRoute("/work");
      return true;
    },
    async closeTerminal(terminalId) {
      if (hasTauriInternals()) {
        await terminalAPI.close(terminalId);
      }
      emitPluginHostEvent("terminal.changed", { terminalId, action: "closed" });
      return true;
    },

    async listAgents() {
      const liveMap = liveTerminalEntries();
      const rows: PluginAgentRow[] = [];
      const seenKeys = new Set<string>();
      for (const [id, entry] of Object.entries(liveMap)) {
        if (!entry?.agent) continue;
        const state: PluginAgentRow["state"] =
          entry.state === "working" || entry.state === "blocked" ? entry.state : "done";
        const title = entry.customLabel || entry.title || null;
        rows.push({
          terminalId: id,
          title,
          agent: entry.agent,
          state,
          stateStartedAt: Date.now(),
          sessionId: null,
          task: null,
        });
        seenKeys.add(`${entry.agent}:${title ?? ""}`);
      }
      const personal =
        typeof usePersonalAgentsStore?.getState === "function"
          ? usePersonalAgentsStore.getState().agents
          : [];
      for (const a of personal) {
        const key = `${a.engine || ""}:${a.name || ""}`;
        if (seenKeys.has(key)) continue;
        rows.push({
          terminalId: null,
          title: a.name || null,
          agent: a.engine || null,
          state: "done",
          stateStartedAt: Date.now(),
          sessionId: null,
          task: null,
        });
      }
      return rows.slice(0, 50);
    },
    async launchAgent({ workspaceId, agent, prompt }) {
      const terminalId = `mode-terminal-agent-${crypto.randomUUID()}`;
      if (hasTauriInternals()) {
        await terminalAPI.startAgent(
          terminalId,
          workspaceId,
          terminalScope,
          agent as TerminalAgentId,
        );
        if (prompt) await terminalAPI.write(terminalId, `${prompt}\n`);
      }
      emitPluginHostEvent("agent.changed", { terminalId, agent, action: "launched" });
      return { terminalId };
    },
    async resumeAgent({ workspaceId, agent, sessionId }) {
      const terminalId = `mode-terminal-agent-${crypto.randomUUID()}`;
      if (hasTauriInternals()) {
        await terminalAPI.startAgent(
          terminalId,
          workspaceId,
          terminalScope,
          agent as TerminalAgentId,
        );
        await terminalAPI.write(terminalId, `--resume ${sessionId}\n`);
      }
      emitPluginHostEvent("agent.changed", { terminalId, agent, sessionId, action: "resumed" });
      return { terminalId, started: true };
    },
    async listAgentSessions(workspaceId, limit) {
      const cap = Math.min(Math.max(limit || 50, 1), 200);
      const liveMap = liveTerminalEntries();
      const terminals =
        hasTauriInternals() && typeof terminalAPI.list === "function"
          ? await terminalAPI.list().catch(() => [])
          : [];
      const sessions: PluginAgentSessionRow[] = [];
      const now = Date.now();
      for (const t of terminals) {
        const live = liveMap[t.id];
        if (!live?.agent) continue;
        if (workspaceId && t.folder && t.folder !== workspaceId) continue;
        sessions.push({
          sessionId: t.id,
          agent: live.agent,
          title: live.customLabel || live.title || t.title || live.agent,
          workspaceId: t.folder || workspaceId || null,
          hostId: "local",
          branch: null,
          createdAt: null,
          updatedAt: now,
          messageCount: 0,
          totalTokens: 0,
          running: Boolean(t.running),
        });
      }
      return {
        sessions: sessions.slice(0, cap),
        truncated: sessions.length > cap,
      };
    },
  };
}
