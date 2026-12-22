// Layout cases ported from Herdr src/layout.rs test module (Apache-2.0).
import { describe, expect, it } from "vitest";
import { closePane, focusPane, paneIds, singlePane, splitPane, swapPanes } from "./tile_layout";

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
});
