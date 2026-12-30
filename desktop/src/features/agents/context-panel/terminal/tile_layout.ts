// The immutable tree uses Misty's PTY ids. The renderer supplies pane rectangles in pixels.
export type Direction = "horizontal" | "vertical";
export type Navigation = "left" | "right" | "up" | "down";
export type Tile =
  | { id: string }
  | {
      direction: Direction;
      ratio: number;
      first: Tile;
      second: Tile;
    };

export interface TileLayout {
  root: Tile;
  focus: string;
  previous?: string;
  zoomed?: boolean;
}

export function singlePane(id: string): TileLayout {
  return { root: { id }, focus: id };
}

export function paneIds(node: Tile): string[] {
  return "id" in node ? [node.id] : [...paneIds(node.first), ...paneIds(node.second)];
}

export function splitRatio(ratio: number) {
  return Number.isFinite(ratio) ? Math.min(0.9, Math.max(0.1, ratio)) : 0.5;
}

function mapLeaves(node: Tile, change: (id: string) => Tile | null): Tile | null {
  if ("id" in node) return change(node.id);
  const first = mapLeaves(node.first, change);
  const second = mapLeaves(node.second, change);
  if (!first) return second;
  if (!second) return first;
  return { ...node, first, second };
}

export function focusPane(layout: TileLayout, id: string): TileLayout {
  if (layout.focus === id || !paneIds(layout.root).includes(id)) return layout;
  return { ...layout, focus: id, previous: layout.focus };
}

export function closePane(layout: TileLayout, id: string): TileLayout | null {
  const ids = paneIds(layout.root);
  const index = ids.indexOf(id);
  if (index < 0) return layout;
  const root = mapLeaves(layout.root, (leaf) => (leaf === id ? null : { id: leaf }));
  if (!root) return null;
  const previous =
    layout.previous && layout.previous !== id && ids.includes(layout.previous)
      ? layout.previous
      : undefined;
  if (layout.focus !== id) return { ...layout, root, previous };
  return { root, focus: previous ?? ids[index + 1] ?? ids[index - 1]! };
}
