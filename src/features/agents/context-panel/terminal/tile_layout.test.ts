// Layout cases ported from Herdr src/layout.rs test module (Apache-2.0).
import { describe, expect, it } from "vitest";
import {
  closePane,
  equalizePaneSizes,
  findInDirection,
  focusPane,
  paneIds,
  resizeFocused,
  setRatioAt,
  singlePane,
  splitPane,
  splitRatio,
  swapPanes,
} from "./tile_layout";

const two = () => splitPane(singlePane("a"), "a", "b", "horizontal");
const three = () => splitPane(two(), "b", "c", "vertical");

describe("terminal tiling", () => {
  it("splits one leaf and keeps the rest of the layout intact", () => {
    const tree = three();
    expect(tree.root).toEqual({
      direction: "horizontal",
      ratio: 0.5,
      first: { id: "a" },
      second: { direction: "vertical", ratio: 0.5, first: { id: "b" }, second: { id: "c" } },
    });
    expect(tree.focus).toBe("c");
    expect(tree.previous).toBe("b");
    expect(splitPane(tree, "missing", "d", "horizontal")).toBe(tree);
    expect(splitPane(tree, "a", "c", "vertical")).toBe(tree);
  });

  it("restores the previous focus once, then falls back to tree order", () => {
    const moved = focusPane(three(), "a");
    const reduced = closePane(moved, "a")!;
    expect(reduced.focus).toBe("c");
    expect(reduced.previous).toBeUndefined();
    expect(closePane(reduced, "c")?.focus).toBe("b");
    expect(closePane(singlePane("a"), "a")).toBeNull();
  });

  it("keeps the remembered pane on a background close and forgets it when closed", () => {
    expect(closePane(three(), "a")).toMatchObject({ focus: "c", previous: "b" });
    expect(closePane(three(), "b")).toMatchObject({ focus: "c", previous: undefined });
  });

  it("swaps leaf IDs while keeping geometry and focus intact", () => {
    const layout = three();
    const moved = swapPanes(layout, "b", "c");
    expect(moved.focus).toBe("c");
    expect(paneIds(moved.root)).toEqual(["a", "c", "b"]);
    expect(swapPanes(moved, "a", "invalid")).toBe(moved);
    expect(swapPanes(moved, "a", "a")).toBe(moved);
    expect(swapPanes(moved, "c", "b")).toEqual(layout);
  });

  it("uses edge, overlap, center, and stable tree order for directional navigation", () => {
    const layout = focusPane(three(), "a");
    const rects = new Map([
      ["a", { left: 0, right: 300, top: 0, bottom: 300 }],
      ["b", { left: 301, right: 600, top: 0, bottom: 120 }],
      ["c", { left: 301, right: 600, top: 121, bottom: 300 }],
    ]);
    expect(findInDirection(layout, "left", rects)).toBeUndefined();
    expect(findInDirection(layout, "right", rects)).toBe("c");
    expect(findInDirection(three(), "up", rects)).toBe("b");
    rects.get("c")!.left = 304;
    expect(findInDirection(layout, "right", rects)).toBe("b");
  });

  it("resizes only the nearest matching border and clamps ratios", () => {
    expect(splitRatio(NaN)).toBe(0.5);
    expect(setRatioAt(three().root, ["second"], 2)).toMatchObject({
      ratio: 0.5,
      second: { ratio: 0.9 },
    });
    expect(resizeFocused(three(), "down")).toMatchObject({
      root: { ratio: 0.5, second: { ratio: 0.55 } },
    });
    expect(resizeFocused(three(), "left", 2)).toMatchObject({
      root: { ratio: 0.1, second: { ratio: 0.5 } },
    });
  });
});

it("balances same-axis peers while preserving perpendicular groups and focus", () => {
  const nested = splitPane(three(), "a", "d", "horizontal");
  const result = equalizePaneSizes({
    ...nested,
    root: setRatioAt(setRatioAt(nested.root, ["second"], 0.75), ["first"], 0.3),
  });
  expect(result.root).toMatchObject({
    ratio: 2 / 3,
    first: { ratio: 0.5 },
    second: { ratio: 0.5 },
  });
  expect(result.focus).toBe(nested.focus);
  expect(result.previous).toBe(nested.previous);
  expect(paneIds(result.root)).toEqual(["a", "d", "b", "c"]);
  expect(equalizePaneSizes(result)).toBe(result);
});
