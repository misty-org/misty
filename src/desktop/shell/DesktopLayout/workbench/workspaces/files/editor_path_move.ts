// Adapted from Orca 298e0587 remap-open-editor-tabs-for-path-change,
// open-editor-move-owner and editor-path-move-inflight. MIT © 2026 Lovecast Inc.
import type { EditorOwner } from "./workspace_drafts";
import type { EditorTabs, EditorTarget } from "./editor_tabs";

export type EditorMove = Readonly<{ from: string; to: string }>;
export type Retarget = (moves: readonly EditorMove[], remapped?: WeakSet<object>) => void;
export const PREVIEWABLE = /\.(?:md|mdx|markdown|html?|csv|tsv)$/i;

export function sameCheckout(owner: EditorOwner, other: EditorOwner) {
  return (
    owner.account === other.account &&
    owner.scope === other.scope &&
    owner.root === other.root &&
    owner.workspaceId === other.workspaceId
  );
}

// Misty's native API takes exact, slash-delimited relative paths. Folding
// case here could accidentally grant a similarly named sibling a new tab.
export const inside = (root: string, path: string) => path === root || path.startsWith(root + "/");
export function movedPath(path: string, moves: readonly EditorMove[]) {
  const move = moves.find(({ from }) => inside(from, path));
  return move ? move.to + path.slice(move.from.length) : path;
}

export function remapOpenEditorTabs(tabs: EditorTabs, moves: readonly EditorMove[]): EditorTabs {
  const map = <T extends EditorTarget>(file: T): T => {
    const relative = movedPath(file.relative, moves);
    if (relative === file.relative) return file;
    // A folder move preserves preview mode. A renamed document with an
    // incompatible extension should open as source.
    return { ...file, relative, preview: file.preview && PREVIEWABLE.test(relative) };
  };
  const files = tabs.files.map(map);
  const fileSeen = new Set<string>();
  for (const file of files) {
    if (fileSeen.has(file.relative)) return tabs;
    fileSeen.add(file.relative);
  }
  const seen = new Set(fileSeen);
  // A stale closed entry at a destination must not reappear next to its
  // moved editor. Keep at most one closed entry in its existing MRU order.
  const closed = tabs.closed.map(map).filter((file) => {
    if (seen.has(file.relative)) return false;
    seen.add(file.relative);
    return true;
  });
  return { files, closed, active: tabs.active && movedPath(tabs.active, moves) };
}

// Serialize moves touching the same local path, including views of a nested
// checkout. Never publish paths or promises across windows. The native save
// lock and other-window dirty guard still decide whether a write may run.
const moving = new Set<readonly string[]>();
export const comparisonKey = (path: string) =>
  path.replaceAll("\\", "/").normalize("NFC").toLowerCase();
export function movingPath(absolute: string) {
  const path = comparisonKey(absolute);
  for (const roots of moving) {
    if (roots.some((root) => inside(root, path) || inside(path, root))) return true;
  }
  return false;
}
export function beginEditorPathMove(paths: readonly string[]) {
  const roots = paths.map(comparisonKey);
  moving.add(roots);
  return () => moving.delete(roots);
}

// Histories may stay mounted while their file panels are temporarily hidden.
const histories = new Map<EditorOwner, Retarget>();
export function trackEditorHistory(owner: EditorOwner, update: Retarget) {
  histories.set(owner, update);
  return () => {
    if (histories.get(owner) === update) histories.delete(owner);
  };
}
export function retargetHistories(
  owner: EditorOwner,
  moves: readonly EditorMove[],
  remapped?: WeakSet<object>,
) {
  for (const [other, update] of histories) if (sameCheckout(owner, other)) update(moves, remapped);
}
