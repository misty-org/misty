import {
  movedPath,
  remapOpenEditorTabs,
  trackEditorHistory,
  type EditorMove,
} from "./editor_path_move";
import { notify } from "@misty/ui";
import {
  prepareEditorRecovery,
  restoreEditorRecovery,
  saveEditorRecovery,
} from "./editor_recovery";
import { useEffect, useState } from "react";
import { createEditorMemory, isDataset, type EditorSnapshot, type EditorTabs } from "./editor_tabs";
import { documentKey, type EditorOwner } from "./workspace_drafts";
import { scopeKeys } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_recovery";
import { validRelative } from "./workspace_files";

// Keep workspace routes and absolute roots out of storage. Window-local
// session storage also leaves no shared Space settings or synced history.
const STORAGE = "misty:workspace-editor.v1";
const MAX_SCOPES = 64;
const MAX_RECENT = 100;
const MAX_TABS = 48;
const isHash = (key: unknown): key is string =>
  typeof key === "string" && /^[a-f0-9]{64}$/.test(key);
const valid = (value: unknown): value is string =>
  typeof value === "string" &&
  value.length <= 4096 &&
  validRelative(value) &&
  !Array.from(value).some((c) => c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127);
const position = (value: unknown) =>
  typeof value === "number" && Number.isSafeInteger(value) && value > 0 && value < 100_000_000
    ? value
    : undefined;
const record = (value: unknown): Record<string, unknown> =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
const array = (value: unknown): unknown[] => (Array.isArray(value) ? value : []);

function targets(raw: unknown, seen: Set<string>) {
  return array(raw).flatMap((value) => {
    const { relative, line, column, preview, pinned } = record(value);
    if (!valid(relative) || seen.has(relative)) return [];
    seen.add(relative);
    return [
      {
        relative,
        line: position(line),
        column: position(line) && position(column),
        preview: isDataset(relative)
          ? preview === true || (preview === undefined && !position(line))
          : preview === true && /\.(?:md|markdown|mdx)$/i.test(relative),
        pinned: pinned === true,
      },
    ];
  });
}

// Only file editor tabs can be serialized. Recreate the shape rather than
// spreading a draft, transient diff/preview document or any extra fields.
function normalizeSnapshot(raw: unknown): EditorSnapshot {
  const { explorerWidth, tabs, split } = record(raw);
  const snapshot: EditorSnapshot = {};
  if (typeof explorerWidth === "number" && explorerWidth >= 20 && explorerWidth <= 55)
    snapshot.explorerWidth = explorerWidth;
  if (tabs) snapshot.tabs = normalizeTabs(tabs);
  if (split) snapshot.split = normalizeTabs(split);
  return snapshot;
}

function normalizeTabs(raw: unknown): EditorTabs {
  const { files, closed, active } = record(raw);
  const seen = new Set<string>();
  const open = targets(files, seen).sort((a, b) => Number(b.pinned) - Number(a.pinned));
  const selected = open.find((file) => file.relative === active);
  const bounded = open.slice(0, MAX_TABS);
  if (selected && !bounded.includes(selected)) bounded[MAX_TABS - 1] = selected;
  return {
    files: bounded,
    active: selected?.relative ?? bounded[0]?.relative,
    closed: targets(closed, seen).slice(0, 20),
  };
}

interface HistoryEntry {
  recent: string[];
  views: [string, EditorSnapshot][];
}

function readEntries() {
  const map = new Map<string, HistoryEntry>();
  try {
    const saved: unknown = JSON.parse(sessionStorage.getItem(STORAGE) ?? "[]");
    for (const row of array(saved).slice(-MAX_SCOPES)) {
      if (!Array.isArray(row) || !isHash(row[0])) continue;
      const { recent, views } = record(row[1]);
      const entry: HistoryEntry = {
        recent: [...new Set(array(recent).slice(0, MAX_RECENT).filter(valid))],
        views: [],
      };
      for (const view of array(views).slice(0, 3)) {
        if (Array.isArray(view) && isHash(view[0]))
          entry.views.push([view[0], normalizeSnapshot(view[1])]);
      }
      map.set(row[0], entry);
    }
  } catch {
    // Storage can be disabled. Keep using in-memory tabs.
  }
  return map;
}

export async function createEditorHistory(owner: EditorOwner) {
  const keys = await scopeKeys(owner);
  const key = documentKey(owner, "");
  const memory = createEditorMemory();
  const entry = keys && readEntries().get(keys.workspace);
  const snapshot = entry?.views.find(([view]) => view === keys?.view)?.[1] ?? entry?.views[0]?.[1];
  if (snapshot) memory.remember(key, snapshot);
  if (keys && !snapshot?.tabs) prepareEditorRecovery(keys.view);
  let hadFiles = Boolean(snapshot?.tabs?.files.length);
  let recent = entry?.recent ?? [];
  let resizing: ReturnType<typeof setTimeout> | undefined;

  const remappedWorkspaces = new WeakMap<WeakSet<object>, Set<string>>();

  function save(visit?: string | null, moves?: readonly EditorMove[], remapped?: WeakSet<object>) {
    if (!keys) return;
    const entries = readEntries();
    const previous = entries.get(keys.workspace);
    const views = previous?.views.filter(([id]) => id !== keys.view) ?? [];
    let applySharedMoves = !!moves;
    if (moves && remapped) {
      let seen = remappedWorkspaces.get(remapped);
      if (!seen) {
        seen = new Set<string>();
        remappedWorkspaces.set(remapped, seen);
      }
      if (seen.has(keys.workspace)) applySharedMoves = false;
      else seen.add(keys.workspace);
    }
    if (moves && applySharedMoves) {
      for (const [id, snapshot] of views) {
        if (!snapshot.tabs) continue;
        snapshot.tabs = remapOpenEditorTabs(snapshot.tabs, moves);
        if (snapshot.split) snapshot.split = remapOpenEditorTabs(snapshot.split, moves);
        void saveEditorRecovery(id, snapshot);
      }
    }
    const clean = normalizeSnapshot(memory.read(key));
    views.unshift([keys.view, clean]);
    // A failed index read must not clear the saved set. Only a real emptying
    // of previously open tabs removes that view's restart metadata.
    if (visit === undefined && clean.tabs && (hadFiles || clean.tabs.files.length)) {
      hadFiles = clean.tabs.files.length > 0;
      void saveEditorRecovery(keys.view, clean);
    }
    recent =
      visit === null
        ? []
        : [
            ...new Set([
              ...(visit ? [visit] : []),
              ...(previous?.recent ?? recent).map((path) =>
                moves && applySharedMoves ? movedPath(path, moves) : path,
              ),
            ]),
          ].slice(0, MAX_RECENT);
    entries.delete(keys.workspace);
    entries.set(keys.workspace, { recent, views: views.slice(0, 3) });
    try {
      sessionStorage.setItem(STORAGE, JSON.stringify([...entries].slice(-MAX_SCOPES)));
    } catch {
      // Storage quota or policy must not block editing.
    }
  }
  return {
    key,
    async restore(signal: AbortSignal) {
      if (!keys || memory.read(key)?.tabs || signal.aborted) return;
      const saved = await restoreEditorRecovery(keys.view, owner, signal);
      if (saved && !signal.aborted && !memory.read(key)?.tabs) {
        hadFiles = true;
        memory.remember(key, normalizeSnapshot(saved));
      }
    },
    memory: {
      read: memory.read,
      remember(ownerKey: string, state: EditorSnapshot) {
        if (key !== ownerKey) return;
        const previous = memory.read(key);
        if (!state.tabs && !state.split && previous?.explorerWidth === state.explorerWidth) return;
        memory.remember(key, state);
        clearTimeout(resizing);
        if (state.tabs || state.split) {
          resizing = undefined;
          save();
        } else
          resizing = setTimeout(() => {
            resizing = undefined;
            save();
          }, 250);
      },
    },
    retarget(moves: readonly EditorMove[], remapped?: WeakSet<object>) {
      const state = memory.read(key);
      if (state?.navigation && !remapped?.has(state.navigation)) {
        state.navigation.remap(moves);
        remapped?.add(state.navigation);
      }
      if (state?.tabs) memory.remember(key, { tabs: remapOpenEditorTabs(state.tabs, moves) });
      if (state?.split) memory.remember(key, { split: remapOpenEditorTabs(state.split, moves) });
      recent = [...new Set(recent.map((path) => movedPath(path, moves)))];
      save(undefined, moves, remapped);
    },
    remember(path: string) {
      if (!valid(path) || recent[0] === path) return;
      recent = [path, ...recent.filter((existing) => existing !== path)].slice(0, MAX_RECENT);
      save(path);
    },
    recent: () => recent,
    clearRecent() {
      recent = [];
      save(null);
    },
    flush() {
      if (resizing === undefined) return;
      clearTimeout(resizing);
      resizing = undefined;
      save();
    },
  };
}

export function useEditorHistory(owner?: EditorOwner, browse = false) {
  const [history, setHistory] = useState<Awaited<ReturnType<typeof createEditorHistory>>>();
  useEffect(() => {
    if (!owner) return;
    let active = true;
    let flush: (() => void) | undefined;
    void createEditorHistory(owner).then((next) => {
      if (!active) return;
      const stop = trackEditorHistory(owner, next.retarget);
      flush = () => {
        stop();
        next.flush();
      };
      setHistory(next);
    });
    return () => {
      active = false;
      flush?.();
    };
  }, [owner]);
  const current = owner && history?.key === documentKey(owner, "") ? history : undefined;
  const [ready, setReady] = useState<typeof current>();
  // Keep recovery inert until Browse files or an explicit file target. If
  // the person leaves while indexing, the pending request cannot open tabs.
  useEffect(() => {
    if (!browse || !current || current === ready) return;
    const controller = new AbortController();
    void current
      .restore(controller.signal)
      .catch((error: unknown) => {
        if (!controller.signal.aborted)
          notify({
            tone: "error",
            message: error instanceof Error ? error.message : String(error),
          });
      })
      .finally(() => {
        if (!controller.signal.aborted) setReady(current);
      });
    return () => controller.abort();
  }, [browse, current, ready]);
  return !browse || current === ready ? current : undefined;
}
