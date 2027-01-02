import { useCallback, useSyncExternalStore } from "react";
import type { StoreApi, UseBoundStore } from "zustand";
import {
  createDeviceSetting,
  readDeviceSetting,
  type DeviceSetting,
} from "@shared/lib/deviceSetting";
import { hasTauriInternals } from "@shared/platform/tauri";
import { invoke } from "./invoke";

export const MODEL_GUIDE_HEADING = "# Model & agent selection guide";
export const MAX_GUIDE_CHARS = 16_000;
const MAX_WORKSPACES = 200;

export const DEFAULT_MODEL_SELECTION_GUIDE = [
  "- Architecture, multi-file planning, and code review: use the strongest available reasoning model at high effort.",
  "- Routine implementation and focused refactors: use a balanced coding model at medium effort.",
  "- Quick exploration, file searches, and small doc updates: use a fast model at low effort.",
  "- When spawning a worker for an independent review or second opinion, prefer a different engine or model family when installed.",
].join("\n");

export interface ModelSelectionGuideState {
  globalGuide: string;
  /** Per-folder guides keyed by normalized absolute folder path (no trailing slash). */
  workspaceGuides: Record<string, string>;
}

const emptyState: ModelSelectionGuideState = { globalGuide: "", workspaceGuides: {} };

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

const objectOf = (value: unknown): Record<string, unknown> | undefined =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;

function normalizeGuides(raw: unknown): ModelSelectionGuideState {
  const record = objectOf(raw);
  if (!record) return emptyState;
  const guides = Object.entries(objectOf(record.workspaceGuides) ?? {})
    .slice(0, MAX_WORKSPACES)
    .map(([folder, guide]) => [normalizeGuideFolderPath(folder), cleanGuideText(guide)])
    .filter(([folder, guide]) => folder && guide);
  return {
    globalGuide: cleanGuideText(record.globalGuide),
    workspaceGuides: Object.fromEntries(guides),
  };
}

let modelGuideStore: UseBoundStore<StoreApi<DeviceSetting<ModelSelectionGuideState>>> | undefined;

function getStore() {
  return (modelGuideStore ??= createDeviceSetting<ModelSelectionGuideState>({
    scope: "shell.model-selection-guides.v1",
    defaults: emptyState,
    normalize: normalizeGuides,
  }));
}

/**
 * Reads an optional checked-in `<folder>/.misty/model-guide.md` file inside a linked local folder.
 * Returns `null` when the file does not exist, is unreadable, or the folder is not linked.
 */
export async function readRepoModelGuideFile(folder: string): Promise<string | null> {
  const cleanFolder = normalizeGuideFolderPath(folder);
  if (!cleanFolder || !hasTauriInternals()) return null;
  const text = await invoke<string | null>("agent_model_guide_read_repo", {
    folder: cleanFolder,
  }).catch(() => null);
  return text?.trim() || null;
}

/**
 * Mirrors the guides, without secrets, to `~/.misty/shared/model_guide.json`, where native engine
 * launches and `misty-agents` helpers read them.
 */
function mirrorToSharedDisk(state: ModelSelectionGuideState): void {
  if (!hasTauriInternals()) return;
  void invoke<void>("agent_model_guide_sync", {
    globalGuide: redactClientSecrets(state.globalGuide),
    workspaceGuides: Object.fromEntries(
      Object.entries(state.workspaceGuides).map(([folder, guide]) => [
        folder,
        redactClientSecrets(guide),
      ]),
    ),
  }).catch(() => undefined);
}

export function useModelSelectionGuideState(): ModelSelectionGuideState {
  const subscribe = useCallback((listener: () => void) => getStore().subscribe(listener), []);
  return useSyncExternalStore(subscribe, () => getStore().getState().value);
}

function change(next: (current: ModelSelectionGuideState) => ModelSelectionGuideState): void {
  getStore().getState().set(next);
  mirrorToSharedDisk(getStore().getState().value);
}

/** The guides as agents may read them: as they are saved now, without secrets. */
export async function readModelSelectionGuides(): Promise<ModelSelectionGuideState> {
  await getStore().getState().load();
  const { globalGuide, workspaceGuides } = getStore().getState().value;
  return {
    globalGuide: redactClientSecrets(globalGuide),
    workspaceGuides: Object.fromEntries(
      Object.entries(workspaceGuides).map(([folder, guide]) => [
        folder,
        redactClientSecrets(guide),
      ]),
    ),
  };
}

export function setGlobalModelSelectionGuide(text: string): void {
  change((current) => ({ ...current, globalGuide: cleanGuideText(text) }));
}

/** An empty text takes the folder's guide away. */
export function setWorkspaceModelSelectionGuide(folderPath: string, text: string): void {
  const key = normalizeGuideFolderPath(folderPath);
  if (!key) return;
  const guide = cleanGuideText(text);
  change((current) => {
    const { [key]: _replaced, ...others } = current.workspaceGuides;
    return { ...current, workspaceGuides: guide ? { ...others, [key]: guide } : others };
  });
}

/**
 * Matches a workspace folder override by exact path or longest parent directory prefix,
 * so worktrees under `<repo>/.worktrees/<branch>` inherit their parent repository's guide.
 */
function findWorkspaceGuideForFolder(
  state: ModelSelectionGuideState,
  folderPath: string | undefined,
): string | undefined {
  const target = normalizeGuideFolderPath(folderPath ?? "");
  let bestKey = "";
  for (const key of Object.keys(state.workspaceGuides)) {
    const holds =
      target === key || (target.startsWith(key) && /[\\/]/.test(target[key.length] ?? ""));
    if (holds && key.length > bestKey.length) bestKey = key;
  }
  return bestKey ? state.workspaceGuides[bestKey] : undefined;
}

/**
 * Combines the repository's `.misty/model-guide.md`, the folder's guide, the Space team's and the
 * person's own, most specific first, into one prompt block. Undefined when there are none.
 */
export function mergeModelSelectionGuides(input: {
  repoFileGuide?: string | null;
  workspaceGuide?: string;
  teamGuide?: string;
  globalGuide?: string;
}): string | undefined {
  const team = input.teamGuide?.trim();
  const sections = [
    ["Repository guide (.misty/model-guide.md)", cleanGuideText(input.repoFileGuide)],
    ["Folder guide", cleanGuideText(input.workspaceGuide)],
    ["Space team guide", team],
    ["Global guide", cleanGuideText(input.globalGuide)],
  ]
    .filter(([, guide]) => guide)
    .map(([title, guide]) => `## ${title}\n${redactClientSecrets(guide!)}`);
  if (!sections.length) return undefined;
  return [
    MODEL_GUIDE_HEADING,
    team
      ? "Follow the instructions below when choosing an agent CLI, model, or reasoning effort for delegated work. More specific repository, folder, and Space team rules take precedence over personal global defaults."
      : "Follow the owner's instructions below when choosing an agent CLI, model, or reasoning effort for delegated work. More specific workspace rules take precedence over global rules.",
    ...sections,
  ].join("\n\n");
}

/** The guide for work in a folder, from the saved settings, its checked-in file and the team's. */
export async function resolveModelSelectionGuide(
  folder: string | undefined,
  teamGuide: string | undefined,
): Promise<string | undefined> {
  await getStore().getState().load();
  const state = getStore().getState().value;
  return mergeModelSelectionGuides({
    globalGuide: state.globalGuide,
    workspaceGuide: findWorkspaceGuideForFolder(state, folder),
    teamGuide,
    repoFileGuide: folder ? await readRepoModelGuideFile(folder) : null,
  });
}

/**
 * Lists known local folders from Build's device repository registry and linked project grants
 * without importing `src/app/` from feature code.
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

  const repositories = objectOf(await readDeviceSetting("shell.local-repositories.v1"));
  for (const item of Object.values(repositories ?? {}).flat()) {
    const { path, name, hidden } = objectOf(item) ?? {};
    if (hidden === true || typeof path !== "string") continue;
    add(path, typeof name === "string" ? name : undefined);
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
