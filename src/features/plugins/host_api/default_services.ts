import { notify } from "@misty/ui";
import { resolvePluginEditorTypography } from "@plugin-protocol/plugins/workers/plugin-host-api-editor-typography";
import type { PluginJsonValue } from "@plugin-protocol/plugins/workers/plugin-host-api";
import { terminalAPI, usePersonalAgentsStore, type TerminalAgentId } from "@/features/agents";
import { commandRegistry } from "@/features/commands";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { confirmAction } from "@/shared/lib/confirm_action";
import { invoke } from "@/shared/platform/native_invoke";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type {
  PluginAgentRow,
  PluginHostServices,
  PluginProjectRow,
  PluginWorkspaceRow,
} from "./types";

const STORAGE_PREFIX = "misty.plugin.storage.v1:";
const SETTINGS_PREFIX = "misty.plugin.settings.v1:";
const HIDDEN_PROJECTS_KEY = "misty.plugin.hidden-projects.v1";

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

let appearanceState = { app: "", terminal: "", mode: "dark" as "dark" | "light" };

export function createDefaultHostServices(): PluginHostServices {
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
    settingsRead: (installId) => readJsonRecord(`${SETTINGS_PREFIX}${installId}`),
    settingsWrite: (installId, next) => writeJsonRecord(`${SETTINGS_PREFIX}${installId}`, next),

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
      const revision = await sha256Hex(JSON.stringify(appearanceState));
      return { revision };
    },
    async applyAppearance({ installId, expectedRevision, app, terminal }) {
      const current = await sha256Hex(JSON.stringify(appearanceState));
      if (current !== expectedRevision) {
        return { ok: false, code: "conflict", error: "Appearance revision mismatch." };
      }
      const mode: "dark" | "light" =
        typeof document !== "undefined" && document.documentElement.dataset.theme === "light"
          ? "light"
          : "dark";
      appearanceState = { app, terminal, mode };
      const revision = await sha256Hex(JSON.stringify(appearanceState));
      return {
        ok: true,
        revision,
        themeId: `plugin:${installId}`,
        mode,
        delivery: "published",
      };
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
      const terminals = hasTauriInternals()
        ? (await terminalAPI.list().catch(() => [])).slice(0, 50).map((t) => ({
            id: t.id,
          }))
        : [];
      return {
        workspaceId: "worktree:default",
        branch: "main",
        displayName: "Workspace",
        terminals,
      };
    },

    async listWorkspaces() {
      const workspaces: PluginWorkspaceRow[] = [];
      return { workspaces, truncated: false };
    },

    async listProjects() {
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

    async openWorkspace() {
      return true;
    },
    async renameWorkspace(_workspaceId, name) {
      return name;
    },
    async createWorkspace({ projectId, name }) {
      const suffix = (name || "worktree").toLowerCase().replace(/[^a-z0-9-]+/g, "-");
      return { workspaceId: `worktree:${projectId}:${suffix}` };
    },
    async setProjectHidden(projectId, hostId, hidden) {
      const map = readJsonRecord(HIDDEN_PROJECTS_KEY);
      map[projectId] = hidden;
      writeJsonRecord(HIDDEN_PROJECTS_KEY, map);
      return { hostId: hostId || "local", hidden };
    },
    async openEditorFile() {
      return true;
    },

    async listTerminals() {
      const rows = hasTauriInternals() ? await terminalAPI.list().catch(() => []) : [];
      return {
        terminals: rows.slice(0, 50).map((t) => ({ id: t.id })),
        truncated: rows.length > 50,
      };
    },
    async createTerminal({ workspaceId, command }) {
      const terminalId = `term-${crypto.randomUUID()}`;
      if (hasTauriInternals()) {
        await terminalAPI.open(terminalId, workspaceId, 120, 36);
        if (command) await terminalAPI.write(terminalId, `${command}\n`);
      }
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
        const text = await terminalAPI.scrollback("", terminalId).catch(() => "");
        const all = text ? text.split(/\r?\n/) : [];
        const sliced = all.slice(-maxLines);
        return { lines: sliced, truncated: all.length > sliced.length };
      }
      return { lines: [], truncated: false };
    },
    async focusTerminal() {
      return true;
    },
    async closeTerminal(terminalId) {
      if (hasTauriInternals()) {
        await terminalAPI.close(terminalId);
      }
      return true;
    },

    async listAgents() {
      const rows = usePersonalAgentsStore.getState().agents;
      return rows.slice(0, 50).map<PluginAgentRow>((a) => ({
        terminalId: null,
        title: a.name || null,
        agent: a.engine || null,
        state: "done",
        stateStartedAt: Date.now(),
        sessionId: null,
        task: null,
      }));
    },
    async launchAgent({ workspaceId, agent, prompt }) {
      const terminalId = `agent-${agent}-${crypto.randomUUID()}`;
      if (hasTauriInternals()) {
        await terminalAPI.startAgent(terminalId, workspaceId, "", agent as TerminalAgentId);
        if (prompt) await terminalAPI.write(terminalId, `${prompt}\n`);
      }
      return { terminalId };
    },
    async resumeAgent({ workspaceId, agent, sessionId }) {
      const terminalId = `resume-${agent}-${crypto.randomUUID()}`;
      if (hasTauriInternals()) {
        await terminalAPI.startAgent(terminalId, workspaceId, "", agent as TerminalAgentId);
        await terminalAPI.write(terminalId, `--resume ${sessionId}\n`);
      }
      return { terminalId, started: true };
    },
    async listAgentSessions() {
      return { sessions: [], truncated: false };
    },
  };
}
