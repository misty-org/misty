import { useCallback, useSyncExternalStore } from "react";
import type { StoreApi, UseBoundStore } from "zustand";
import { createDeviceSetting, type DeviceSetting } from "@/shared/lib/device_setting";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "./invoke";

export const MODEL_SELECTION_GUIDE_SCOPE = "shell.model-selection-guides.v1";
const MAX_GUIDE_CHARS = 16_000;
const MAX_WORKSPACES = 200;

export const DEFAULT_MODEL_SELECTION_GUIDE = [
  "- Architecture, multi-file planning, and code review: use the strongest available reasoning model at high effort.",
  "- Routine implementation and focused refactors: use a balanced coding model at medium effort.",
  "- Quick exploration, file searches, and small doc updates: use a fast model at low effort.",
  "- When spawning a worker for an independent review or second opinion, prefer a different engine or model family when installed.",
].join("\n");

export interface ModelSelectionGuideState {
  version: 1;
  globalGuide: string;
  /** Per-folder guides keyed by normalized absolute folder path (no trailing slash). */
  workspaceGuides: Record<string, string>;
  updatedAt: number;
}

export interface EffectiveModelSelectionGuide {
  /** Merged plain-text guide (empty when none configured). */
  merged: string;
  /** Ready-to-inject prompt/instructions block (undefined when none configured). */
  promptBlock?: string;
  sources: {
    repoFile?: string;
    workspace?: string;
    global?: string;
  };
}

export interface ModelGuideMirrorPayload {
  globalGuide: string;
  workspaceGuides: Record<string, string>;
}

const emptyState: ModelSelectionGuideState = {
  version: 1,
  globalGuide: "",
  workspaceGuides: {},
  updatedAt: 0,
};

const SECRET_PATTERNS: readonly RegExp[] = [
  /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)/g,
  /\bsk-[A-Za-z0-9_-]{8,}/gi,
  /\b(?:gh[pousr]_|github_pat_|glpat-|xox[abprs]-)[A-Za-z0-9_-]{10,}/g,
  /\bAKIA[0-9A-Z]{16}\b/g,
  /\bbearer\s+\S+/gi,
  /\bapi[_-]?key\s*[=:]\s*\S+/gi,
  /\btoken\s*[=:]\s*\S+/gi,
];

function redactClientSecrets(text: string): string {
  let out = text;
  for (const pattern of SECRET_PATTERNS) {
    out = out.replace(pattern, "***");
  }
  return out;
}

export function normalizeGuideFolderPath(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if (trimmed === "/" || /^[A-Za-z]:[\\/]?$/.test(trimmed)) return trimmed;
  return trimmed.replace(/[\\/]+$/, "");
}

function cleanGuideText(raw: unknown): string {
  if (typeof raw !== "string") return "";
  // eslint-disable-next-line no-control-regex -- control characters are what it takes out
  const cleaned = raw.replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F]/g, "");
  const trimmed = cleaned.trim();
  if (!trimmed) return "";
  return trimmed.length > MAX_GUIDE_CHARS ? trimmed.slice(0, MAX_GUIDE_CHARS) : trimmed;
}

export function normalizeModelSelectionGuideState(raw: unknown): ModelSelectionGuideState {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return emptyState;
  const record = raw as Partial<ModelSelectionGuideState>;
  const globalGuide = cleanGuideText(record.globalGuide);
  const workspaceGuides: Record<string, string> = {};
  if (
    record.workspaceGuides &&
    typeof record.workspaceGuides === "object" &&
    !Array.isArray(record.workspaceGuides)
  ) {
    let count = 0;
    for (const [folder, value] of Object.entries(record.workspaceGuides)) {
      if (count >= MAX_WORKSPACES) break;
      const key = normalizeGuideFolderPath(folder);
      const guide = cleanGuideText(value);
      if (!key || !guide) continue;
      workspaceGuides[key] = guide;
      count += 1;
    }
  }
  const updatedAt =
    typeof record.updatedAt === "number" &&
    Number.isFinite(record.updatedAt) &&
    record.updatedAt > 0
      ? record.updatedAt
      : 0;
  return {
    version: 1,
    globalGuide,
    workspaceGuides,
    updatedAt,
  };
}

let modelGuideStore: UseBoundStore<StoreApi<DeviceSetting<ModelSelectionGuideState>>> | undefined;

function getStore() {
  return (modelGuideStore ??= createDeviceSetting<ModelSelectionGuideState>({
    scope: MODEL_SELECTION_GUIDE_SCOPE,
    defaults: emptyState,
    normalize: normalizeModelSelectionGuideState,
  }));
}

/**
 * Mirrors the non-secret model selection guides to `~/.misty/shared/model_guide.json`
 * so native engine launches and `misty-agents` helper spawning can read them on disk.
 */
export async function syncModelSelectionGuideSnapshot(
  payload: ModelGuideMirrorPayload,
): Promise<{ ok: boolean; error?: string }> {
  if (!hasTauriInternals()) return { ok: false };
  try {
    await invoke<void>("agent_model_guide_sync", {
      globalGuide: payload.globalGuide,
      workspaceGuides: payload.workspaceGuides,
    });
    return { ok: true };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { ok: false, error: message };
  }
}

/**
 * Reads an optional checked-in `<folder>/.misty/model-guide.md` file inside a linked local folder.
 * Returns `null` when the file does not exist, is unreadable, or the folder is not linked.
 */
export async function readRepoModelGuideFile(
  account: string,
  folder: string,
): Promise<string | null> {
  const cleanFolder = normalizeGuideFolderPath(folder);
  if (!cleanFolder || !hasTauriInternals()) return null;

  try {
    const text = await invoke<string | null>("agent_model_guide_read_repo", {
      folder: cleanFolder,
    });
    if (typeof text === "string" && text.trim()) return text.trim();
    if (text === null) return null;
  } catch {
    // Fall back to `project_read_file` when the dedicated command is not yet registered.
  }

  if (!account.trim()) return null;
  try {
    const guidePath = `${cleanFolder}/.misty/model-guide.md`;
    const file = await invoke<{ content?: string; binary?: boolean }>("project_read_file", {
      account,
      path: guidePath,
      workspaceRoot: cleanFolder,
    });
    if (file && !file.binary && typeof file.content === "string" && file.content.trim()) {
      return file.content.trim();
    }
  } catch {
    // Missing file or unlinked folder is normal.
  }
  return null;
}

function mirrorToSharedDisk(state: ModelSelectionGuideState): void {
  const safeGlobal = redactClientSecrets(state.globalGuide);
  const safeWorkspaces: Record<string, string> = {};
  for (const [folder, guide] of Object.entries(state.workspaceGuides)) {
    const cleaned = redactClientSecrets(guide);
    if (cleaned) safeWorkspaces[folder] = cleaned;
  }
  void syncModelSelectionGuideSnapshot({
    globalGuide: safeGlobal,
    workspaceGuides: safeWorkspaces,
  });
}

export function useModelSelectionGuideState(): ModelSelectionGuideState {
  const subscribe = useCallback((listener: () => void) => getStore().subscribe(listener), []);
  return useSyncExternalStore(subscribe, () => getStore().getState().value);
}

export function getModelSelectionGuideState(): ModelSelectionGuideState {
  return getStore().getState().value;
}

export async function loadModelSelectionGuideState(): Promise<ModelSelectionGuideState> {
  try {
    await getStore().getState().load();
  } catch {
    // Keep current in-memory state when running outside Tauri.
  }
  return getStore().getState().value;
}

export function setGlobalModelSelectionGuide(text: string): ModelSelectionGuideState {
  const cleaned = cleanGuideText(text);
  let saved = emptyState;
  getStore()
    .getState()
    .set((current) => {
      saved = {
        ...current,
        version: 1,
        globalGuide: cleaned,
        updatedAt: Date.now(),
      };
      return saved;
    });
  mirrorToSharedDisk(saved);
  return saved;
}

export function setWorkspaceModelSelectionGuide(
  folderPath: string,
  text: string,
): ModelSelectionGuideState {
  const key = normalizeGuideFolderPath(folderPath);
  if (!key) return getModelSelectionGuideState();
  const cleaned = cleanGuideText(text);
  let saved = emptyState;
  getStore()
    .getState()
    .set((current) => {
      const nextWorkspaces = { ...current.workspaceGuides };
      if (cleaned) {
        nextWorkspaces[key] = cleaned;
      } else {
        delete nextWorkspaces[key];
      }
      saved = {
        ...current,
        version: 1,
        workspaceGuides: nextWorkspaces,
        updatedAt: Date.now(),
      };
      return saved;
    });
  mirrorToSharedDisk(saved);
  return saved;
}

export function removeWorkspaceModelSelectionGuide(folderPath: string): ModelSelectionGuideState {
  return setWorkspaceModelSelectionGuide(folderPath, "");
}

/**
 * Matches a workspace folder override by exact path or longest parent directory prefix,
 * so worktrees under `<repo>/.worktrees/<branch>` inherit their parent repository's guide.
 */
export function findWorkspaceGuideForFolder(
  state: ModelSelectionGuideState,
  folderPath: string | undefined,
): string | undefined {
  if (!folderPath) return undefined;
  const target = normalizeGuideFolderPath(folderPath);
  if (!target) return undefined;
  if (Object.prototype.hasOwnProperty.call(state.workspaceGuides, target)) {
    const exact = state.workspaceGuides[target]?.trim();
    if (exact) return exact;
  }
  let bestKey = "";
  let bestGuide: string | undefined;
  for (const [key, value] of Object.entries(state.workspaceGuides)) {
    const guide = value.trim();
    if (!guide) continue;
    if (
      target.length > key.length &&
      target.startsWith(key) &&
      (target[key.length] === "/" || target[key.length] === "\\") &&
      key.length > bestKey.length
    ) {
      bestKey = key;
      bestGuide = guide;
    }
  }
  return bestGuide;
}

/**
 * Combines repository `.misty/model-guide.md`, per-folder Settings override, and global guide
 * in precedence order (most specific first) so workspace rules refine global rules.
 */
export function mergeModelSelectionGuides(input: {
  globalGuide?: string | null;
  workspaceGuide?: string | null;
  repoFileGuide?: string | null;
}): EffectiveModelSelectionGuide {
  const repoFile = cleanGuideText(input.repoFileGuide ?? "") || undefined;
  const workspace = cleanGuideText(input.workspaceGuide ?? "") || undefined;
  const global = cleanGuideText(input.globalGuide ?? "") || undefined;

  const sections: string[] = [];
  if (repoFile) {
    sections.push(`## Repository guide (.misty/model-guide.md)\n${redactClientSecrets(repoFile)}`);
  }
  if (workspace) {
    sections.push(`## Folder guide\n${redactClientSecrets(workspace)}`);
  }
  if (global) {
    sections.push(`## Global guide\n${redactClientSecrets(global)}`);
  }

  if (sections.length === 0) {
    return {
      merged: "",
      promptBlock: undefined,
      sources: {},
    };
  }

  const merged = sections.join("\n\n");
  const promptBlock = [
    "# Model & agent selection guide",
    "Follow the owner's instructions below when choosing an agent CLI, model, or reasoning effort for delegated work. More specific workspace rules take precedence over global rules.",
    merged,
  ].join("\n\n");

  return {
    merged,
    promptBlock,
    sources: {
      ...(repoFile ? { repoFile } : {}),
      ...(workspace ? { workspace } : {}),
      ...(global ? { global } : {}),
    },
  };
}

/**
 * Resolves the effective merged model selection guide for a given account and folder,
 * combining persisted device settings (`shell.model-selection-guides.v1`) and any
 * checked-in `<folder>/.misty/model-guide.md`.
 */
export async function resolveEffectiveModelSelectionGuide(options: {
  account?: string;
  folder?: string;
  refresh?: boolean;
}): Promise<EffectiveModelSelectionGuide> {
  const state = options.refresh
    ? await loadModelSelectionGuideState()
    : getModelSelectionGuideState();
  const workspaceGuide = findWorkspaceGuideForFolder(state, options.folder);
  const repoFileGuide =
    options.folder && options.account
      ? await readRepoModelGuideFile(options.account, options.folder).catch(() => null)
      : null;
  return mergeModelSelectionGuides({
    globalGuide: state.globalGuide,
    workspaceGuide,
    repoFileGuide,
  });
}

/**
 * Lists known local folders from Build's device repository registry and linked project grants
 * without importing `src/desktop/` from feature code.
 */
export async function listKnownLocalGuideFolders(
  account: string,
): Promise<Array<{ path: string; name: string }>> {
  if (!hasTauriInternals()) return [];
  const seen = new Map<string, string>();
  const add = (rawPath: string, rawName?: string) => {
    const clean = normalizeGuideFolderPath(rawPath);
    if (!clean || clean.startsWith("device:") || clean.startsWith("ssh:") || seen.has(clean)) {
      return;
    }
    const fallback = clean.split(/[\\/]/).filter(Boolean).pop() || clean;
    seen.set(clean, rawName?.trim() || fallback);
  };

  try {
    const stored = await invoke<{ state?: unknown }>("settings_session_state", {
      scope: "shell.local-repositories.v1",
    });
    const unwrapped =
      stored?.state &&
      typeof stored.state === "object" &&
      (stored.state as { deviceSetting?: number }).deviceSetting === 1
        ? (stored.state as { value?: unknown }).value
        : stored?.state;
    if (unwrapped && typeof unwrapped === "object" && !Array.isArray(unwrapped)) {
      for (const entries of Object.values(unwrapped as Record<string, unknown>)) {
        if (!Array.isArray(entries)) continue;
        for (const item of entries) {
          if (!item || typeof item !== "object") continue;
          const rec = item as { path?: unknown; name?: unknown; hidden?: unknown };
          if (rec.hidden === true || typeof rec.path !== "string") continue;
          add(rec.path, typeof rec.name === "string" ? rec.name : undefined);
        }
      }
    }
  } catch {
    // Ignore when not available.
  }

  if (account.trim()) {
    try {
      const linked = await invoke<string[]>("space_folders_linked", { account });
      for (const folder of linked ?? []) {
        if (typeof folder === "string") add(folder);
      }
    } catch {
      // Ignore when not available.
    }
  }

  return [...seen.entries()]
    .map(([path, name]) => ({ path, name }))
    .sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path));
}
