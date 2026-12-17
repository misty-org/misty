// Ported from Orca renderer/src/lib/editor/navigation/navigation-history.ts.
// MIT, Copyright (c) 2026 Lovecast Inc. Each mounted WorkspaceFiles has a
// distinct owner, so the instance itself replaces Orca's worktree map.
import { movedPath, PREVIEWABLE, type EditorMove } from "./editor_path_move";
import type { EditorTabs, EditorTarget } from "./editor_tabs";

export type EditorLocation = Required<EditorTarget>;
export type Direction = "back" | "forward";
const MAX_HISTORY_ENTRIES = 60;
const COALESCE_LINE_DISTANCE = 8;

export function locationOf(tab: EditorTarget): EditorLocation {
  return {
    relative: tab.relative,
    line: tab.line ?? 1,
    column: tab.column ?? 1,
    preview: !!tab.preview,
  };
}

export function withCursor(tabs: EditorTabs, location: EditorLocation | undefined) {
  if (!location || location.relative !== tabs.active) return tabs;
  const index = tabs.files.findIndex((tab) => tab.relative === location.relative);
  const file = tabs.files[index];
  if (
    !file ||
    !!file.preview !== location.preview ||
    ((file.line ?? 1) === location.line && (file.column ?? 1) === location.column)
  )
    return tabs;
  const files = [...tabs.files];
  files[index] = { ...file, line: location.line, column: location.column };
  return { ...tabs, files };
}

export class EditorNavigationHistory {
  private readonly back: EditorLocation[] = [];
  private readonly forward: EditorLocation[] = [];
  current?: EditorLocation;

  get available() {
    return (this.back.length ? 1 : 0) | (this.forward.length ? 2 : 0);
  }

  // A file may have shrunk since the visit. Keep both stacks intact when
  // the editor clamps a jump to a valid cursor in its current document.
  restored(location: EditorLocation) {
    if (this.current?.relative === location.relative && this.current.preview === location.preview)
      this.current = location;
  }

  // Nearby cursor changes and typing update the current stop. Explicit
  // jumps, file switches and preview changes always get their own stop.
  record(location: EditorLocation, forceNewEntry = false) {
    const prev = this.current;
    if (prev) {
      const same = prev.relative === location.relative && prev.preview === location.preview;
      if (same && prev.line === location.line && prev.column === location.column) return;
      if (!forceNewEntry && same && Math.abs(prev.line - location.line) <= COALESCE_LINE_DISTANCE) {
        this.current = location;
        return;
      }
      this.back.push(prev);
      if (this.back.length > MAX_HISTORY_ENTRIES) this.back.shift();
      this.forward.length = 0;
    }
    this.current = location;
  }

  remap(moves: readonly EditorMove[]) {
    for (const point of [...this.back, ...this.forward, this.current]) {
      if (!point) continue;
      const next = movedPath(point.relative, moves);
      if (next !== point.relative) {
        point.relative = next;
        point.preview = point.preview && PREVIEWABLE.test(next);
      }
    }
  }

  step(direction: Direction) {
    const target = this[direction].pop();
    if (!target) return;
    const opposite = direction === "back" ? this.forward : this.back;
    if (this.current) {
      opposite.push(this.current);
      if (opposite.length > MAX_HISTORY_ENTRIES) opposite.shift();
    }
    this.current = target;
    return target;
  }
}
