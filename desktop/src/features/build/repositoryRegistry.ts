import { useMemo } from "react";
import { accountGlobalKey, createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import { spaceWindow } from "@app/windows";
import { folderOn, hostOf, parseRemoteFolder } from "@misty/core/project/remoteFolder";

export interface LocalRepositoryEntry {
  id: string;
  name: string;
  /** An address when the repository is on another computer. */
  path: string;
  isGit: boolean;
  /** The computer that has it. */
  executionHostId: string;
  pinned?: boolean;
  hidden?: boolean;
  folded?: boolean;
  /** New chats in it get a worktree of their own, unless another place is asked for. */
  chatsInWorktree?: boolean;
  addedAt: number;
  /** The Spaces whose Work lists it. One from before that has none, and shows in each. */
  spaceIds?: string[];
  /** Explicit Space Project link overrides per Space (`""` means explicitly unlinked). */
  linkedSpaceProjects?: Record<string, string>;
}

const empty: LocalRepositoryEntry[] = [];

export function normalizeRepositoryPath(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if (trimmed === "/" || /^[A-Za-z]:[\\/]?$/.test(trimmed)) return trimmed;
  return trimmed.replace(/[\\/]+$/, "");
}

export function repositoryNameFromPath(path: string): string {
  const clean = normalizeRepositoryPath(path);
  const parts = clean.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || clean || "Repository";
}

export function normalizeRepositoryList(raw: unknown): LocalRepositoryEntry[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const seen = new Set<string>();
  const out: LocalRepositoryEntry[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const entry = item as Partial<LocalRepositoryEntry>;
    const path = typeof entry.path === "string" ? normalizeRepositoryPath(entry.path) : "";
    if (!path || seen.has(path)) continue;
    seen.add(path);
    const id =
      typeof entry.id === "string" && /^repo-[a-zA-Z0-9_-]{4,80}$/.test(entry.id)
        ? entry.id
        : `repo-${out.length + 1}`;
    const name =
      typeof entry.name === "string" && entry.name.trim()
        ? entry.name.trim().slice(0, 100)
        : repositoryNameFromPath(path);
    out.push({
      id,
      name,
      path,
      isGit: entry.isGit !== false,
      executionHostId:
        typeof entry.executionHostId === "string" && entry.executionHostId.trim()
          ? entry.executionHostId.trim().slice(0, 320)
          : "local",
      ...(entry.pinned === true ? { pinned: true } : {}),
      ...(entry.hidden === true ? { hidden: true } : {}),
      ...(entry.folded === true ? { folded: true } : {}),
      ...(entry.chatsInWorktree === true ? { chatsInWorktree: true } : {}),
      addedAt:
        typeof entry.addedAt === "number" && Number.isFinite(entry.addedAt) && entry.addedAt > 0
          ? entry.addedAt
          : 0,
      ...(Array.isArray(entry.spaceIds) && entry.spaceIds.length
        ? { spaceIds: entry.spaceIds.filter((id) => typeof id === "string" && id).slice(0, 50) }
        : {}),
      ...(entry.linkedSpaceProjects && typeof entry.linkedSpaceProjects === "object"
        ? {
            linkedSpaceProjects: Object.fromEntries(
              Object.entries(entry.linkedSpaceProjects)
                .filter(([k, v]) => typeof k === "string" && k && typeof v === "string")
                .slice(0, 50),
            ),
          }
        : {}),
    });
  }
  return out;
}

// Strictly device-local. Repositories live in the global Work zone and never sync to Spaces.
const storage = createDeviceSettingMap<LocalRepositoryEntry[]>({
  scope: "shell.local-repositories.v1",
  normalize: normalizeRepositoryList,
  keyOf: accountGlobalKey,
});

/**
 * An older version kept a repository on another computer as a path here and a host. It is that
 * path on that host, never a folder here.
 */
const placed = (entry: LocalRepositoryEntry): LocalRepositoryEntry => {
  const path = parseRemoteFolder(entry.path)
    ? entry.path
    : folderOn(entry.executionHostId, entry.path);
  return { ...entry, path, executionHostId: hostOf(path) };
};

export function useRepositoryRegistry(scope: string | undefined): LocalRepositoryEntry[] {
  const kept = storage.useEntry(scope);
  return useMemo(() => kept?.map(placed) ?? empty, [kept]);
}

export const getLocalRepositories = (scope: string): LocalRepositoryEntry[] =>
  storage.get(scope)?.map(placed) ?? empty;

export const subscribeLocalRepositories = (listener: () => void) => storage.subscribe(listener);

/** Where a folder is when an older version kept it as a path here in a repository on another computer. */
function placeIn(kept: readonly LocalRepositoryEntry[] | undefined, folder: string): string {
  if (!kept || parseRemoteFolder(folder)) return folder;
  const path = normalizeRepositoryPath(folder);
  const [repository] = kept
    .filter((entry) => path === entry.path || path.startsWith(`${entry.path}/`))
    .sort((a, b) => b.path.length - a.path.length);
  return repository ? folderOn(repository.executionHostId, folder) : folder;
}

export const placeFolder = (scope: string, folder: string): string =>
  placeIn(storage.get(scope), folder);

export function usePlacedFolder<T extends string | undefined>(
  scope: string | undefined,
  folder: T,
): T {
  const kept = storage.useEntry(scope);
  return (folder ? placeIn(kept, folder) : folder) as T;
}

export function addLocalRepository(
  scope: string,
  input: {
    path: string;
    name?: string;
    isGit?: boolean;
    /** The Space it is added to. Left out, the window's. */
    spaceId?: string | null;
  },
): LocalRepositoryEntry | undefined {
  const path = normalizeRepositoryPath(input.path);
  const spaceId = input.spaceId === undefined ? spaceWindow().spaceId : input.spaceId;
  if (!path) return undefined;
  let result: LocalRepositoryEntry | undefined;
  storage.set(scope, (prev = empty) => {
    const existing = prev.find((item) => placed(item).path === path);
    if (existing) {
      result = {
        ...existing,
        name: input.name?.trim() || existing.name,
        isGit: input.isGit ?? existing.isGit,
        hidden: false,
        // One without Spaces shows in each already.
        ...(spaceId && existing.spaceIds
          ? { spaceIds: [...new Set([...existing.spaceIds, spaceId])] }
          : {}),
      };
      return prev.map((item) => (item.id === existing.id ? result! : item));
    }
    result = {
      id: `repo-${crypto.randomUUID()}`,
      name: input.name?.trim() || repositoryNameFromPath(path),
      path,
      isGit: input.isGit ?? true,
      executionHostId: hostOf(path),
      addedAt: Date.now(),
      ...(spaceId ? { spaceIds: [spaceId] } : {}),
    };
    return [...prev, result];
  });
  return result;
}

export function updateLocalRepository(
  scope: string,
  id: string,
  patch: Partial<
    Pick<
      LocalRepositoryEntry,
      | "name"
      | "isGit"
      | "pinned"
      | "hidden"
      | "folded"
      | "chatsInWorktree"
      | "spaceIds"
      | "linkedSpaceProjects"
    >
  >,
) {
  storage.set(scope, (prev = empty) =>
    prev.map((item) =>
      item.id === id
        ? {
            ...item,
            ...patch,
            name: patch.name !== undefined ? patch.name.trim() || item.name : item.name,
          }
        : item,
    ),
  );
}

/** Where a new chat in a folder works when nobody asked for a place. */
export const usualCheckout = (
  repo: Pick<LocalRepositoryEntry, "isGit" | "chatsInWorktree">,
): "local" | "worktree" => (repo.isGit && repo.chatsInWorktree ? "worktree" : "local");

export function removeLocalRepository(scope: string, id: string) {
  storage.set(scope, (prev = empty) => prev.filter((item) => item.id !== id));
}
