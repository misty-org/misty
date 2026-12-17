// Adapted from Herdr src/layout.rs (Apache-2.0, fc0f99a5c54e40e60270c4f91c20ebaef03bb924).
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

export function splitPane(layout: TileLayout, target: string, id: string, direction: Direction) {
  const ids = paneIds(layout.root);
  if (!ids.includes(target) || ids.includes(id)) return layout;
  const root = mapLeaves(layout.root, (leaf) =>
    leaf === target
      ? { direction, ratio: 0.5, first: { id: target }, second: { id } }
      : { id: leaf },
  )!;
  return focusPane({ ...layout, root, zoomed: false }, id);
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

export function swapPanes(layout: TileLayout, a: string, b: string) {
  const ids = paneIds(layout.root);
  if (a === b || !ids.includes(a) || !ids.includes(b)) return layout;
  const root = mapLeaves(layout.root, (id) => ({ id: id === a ? b : id === b ? a : id }))!;
  return { ...layout, root };
}

// A path is the ordered sequence of branches taken from the root.
export type SplitPath = ("first" | "second")[];

export function setRatioAt(node: Tile, path: SplitPath, ratio: number): Tile {
  if ("id" in node) return node;
  const [part, ...rest] = path;
  if (part) {
    const child = setRatioAt(node[part], rest, ratio);
    return child === node[part] ? node : { ...node, [part]: child };
  }
  const next = splitRatio(ratio);
  return Math.abs(next - node.ratio) < 0.00001 ? node : { ...node, ratio: next };
}

export function resizeFocused(layout: TileLayout, nav: Navigation, delta = 0.05) {
  const direction = nav === "left" || nav === "right" ? "horizontal" : "vertical";
  const grows = nav === "right" || nav === "down";
  const path: SplitPath = [];
  const edges: { path: SplitPath; ratio: number; requested: boolean }[] = [];
  let node = layout.root;
  while (!("id" in node)) {
    const first = paneIds(node.first).includes(layout.focus);
    if (node.direction === direction) {
      edges.unshift({ path: [...path], ratio: node.ratio, requested: first === grows });
    }
    const part = first ? "first" : "second";
    node = node[part];
    path.push(part);
  }
  // Match the requested edge first, then its opposite at an outer border.
  const edge = edges.find((e) => e.requested) ?? edges[0];
  if (!edge) return layout;
  return {
    ...layout,
    root: setRatioAt(layout.root, edge.path, edge.ratio + (grows ? delta : -delta)),
  };
}

type Rect = Pick<DOMRect, "left" | "right" | "top" | "bottom">;

/** Herdr's find_in_direction ranks edge distance, overlap, center distance, then tree order. */
export function findInDirection(layout: TileLayout, nav: Navigation, rects: Map<string, Rect>) {
  const from = rects.get(layout.focus);
  if (!from) return;
  const horizontal = nav === "left" || nav === "right";
  const start = horizontal ? "top" : "left";
  const end = horizontal ? "bottom" : "right";
  const candidates = [];
  for (const id of paneIds(layout.root)) {
    const to = rects.get(id);
    if (!to || id === layout.focus) continue;
    const edge =
      nav === "left"
        ? from.left - to.right
        : nav === "right"
          ? to.left - from.right
          : nav === "up"
            ? from.top - to.bottom
            : to.top - from.bottom;
    const overlap = Math.min(from[end], to[end]) - Math.max(from[start], to[start]);
    if (edge < 0 || overlap <= 0) continue;
    const center = Math.abs(from[start] + from[end] - to[start] - to[end]);
    candidates.push({ id, edge, overlap, center });
  }
  return candidates.sort(
    (a, b) => a.edge - b.edge || b.overlap - a.overlap || a.center - b.center,
  )[0]?.id;
}

// Adapted from Orca's pane-manager/pane-layout/pane-tree-equalization.ts.
// Same-axis descendants share their parent's space as peers. A perpendicular
// group contributes one column or row and balances its own children separately.
export function equalizePaneSizes(layout: TileLayout): TileLayout {
  function balance(node: Tile, parent?: Direction): { tile: Tile; weight: number } {
    if ("id" in node) return { tile: node, weight: 1 };
    const a = balance(node.first, node.direction);
    const b = balance(node.second, node.direction);
    const weight = a.weight + b.weight;
    const ratio = splitRatio(a.weight / weight);
    const tile =
      node.first === a.tile && node.second === b.tile && Math.abs(node.ratio - ratio) < 0.00001
        ? node
        : { ...node, ratio, first: a.tile, second: b.tile };
    return { tile, weight: node.direction === parent ? weight : 1 };
  }
  const { tile } = balance(layout.root);
  return tile === layout.root ? layout : { ...layout, root: tile };
}
