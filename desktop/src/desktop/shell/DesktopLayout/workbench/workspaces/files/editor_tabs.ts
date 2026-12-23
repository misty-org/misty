import type { FileTarget } from "./workspace_files";
import type { EditorNavigationHistory } from "./editor_navigation";

export const isDataset = (path: string) => /\.(csv|tsv)$/i.test(path);

export interface EditorTarget extends FileTarget {
  preview?: boolean;
}
interface EditorTab extends EditorTarget {
  pinned: boolean;
}
export interface EditorTabs {
  files: readonly EditorTab[];
  active?: string;
  closed: readonly EditorTarget[];
}

export interface EditorSnapshot {
  tabs?: EditorTabs;
  /** The second code pane's files. */
  split?: EditorTabs;
  explorerWidth?: number;
  // Stays in the live workspace view. normalizeSnapshot excludes it from session storage.
  navigation?: EditorNavigationHistory;
}

// Live tabs are separate from persisted, bounded navigation metadata.
export function createEditorMemory() {
  let snapshot: { key: string; state: EditorSnapshot } | undefined;
  return {
    read(key: string) {
      return snapshot?.key === key ? snapshot.state : undefined;
    },
    remember(key: string, state: EditorSnapshot) {
      snapshot = { key, state: snapshot?.key === key ? { ...snapshot.state, ...state } : state };
    },
  };
}

export function initialTabs(
  pending: readonly string[],
  cached?: EditorTabs,
  target?: EditorTarget,
): EditorTabs {
  const files = [...(cached?.files ?? [])];
  for (const relative of pending) {
    if (!files.some((tab) => tab.relative === relative))
      files.push({ relative, pinned: false, ...(isDataset(relative) ? { preview: true } : {}) });
  }
  const tabs = {
    files,
    active: cached?.active ?? pending[0],
    closed: (cached?.closed ?? []).filter((tab) => !pending.includes(tab.relative)),
  };
  return target ? openFile(tabs, target) : tabs;
}

export function openFile(state: EditorTabs, target: EditorTarget): EditorTabs {
  const path = target.relative;
  const files = [...state.files];
  const index = files.findIndex((tab) => tab.relative === path);
  const tab = {
    relative: path,
    line: target.line ?? files[index]?.line,
    column: target.line === undefined ? files[index]?.column : target.column,
    preview:
      target.preview ??
      (target.line === undefined && (files[index]?.preview ?? (isDataset(path) || undefined))),
    pinned: files[index]?.pinned ?? false,
  };
  if (index < 0) files.push(tab);
  else files[index] = tab;
  return {
    files,
    active: path,
    closed: state.closed.filter((tab) => tab.relative !== path),
  };
}

export function moveFile(state: EditorTabs, path: string, index?: number): EditorTabs {
  const current = state.files.find((tab) => tab.relative === path);
  if (!current) return state;
  const files = state.files.filter((tab) => tab !== current);
  const boundary = files.filter((tab) => tab.pinned).length;
  if (index === undefined) {
    files.splice(boundary, 0, { ...current, pinned: !current.pinned });
  } else {
    files.splice(
      current.pinned ? Math.min(index, boundary) : Math.max(index, boundary),
      0,
      current,
    );
  }
  return { ...state, files };
}

// Pass only paths the user actually chose. A file opened while confirming
// another tab's discard must survive the pending interaction.
export function closeFiles(state: EditorTabs, paths: ReadonlySet<string>): EditorTabs {
  const index = state.files.findIndex((tab) => tab.relative === state.active);
  const files = state.files.filter((tab) => !paths.has(tab.relative));
  if (files.length === state.files.length) return state;
  const removed = state.files.filter((tab) => paths.has(tab.relative));
  const closed = [
    ...removed.filter((tab) => tab.relative === state.active),
    ...removed.filter((tab) => tab.relative !== state.active).reverse(),
    ...state.closed,
  ].slice(0, 20);
  const active =
    state.active && paths.has(state.active)
      ? (state.files.slice(index + 1).find((tab) => !paths.has(tab.relative)) ?? files.at(-1))
          ?.relative
      : state.active;
  return { files, active, closed };
}
