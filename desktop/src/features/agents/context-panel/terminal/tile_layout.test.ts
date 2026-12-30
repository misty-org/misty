import { describe, expect, it } from "vitest";
import { closePane, focusPane, singlePane, type TileLayout } from "./tile_layout";

const three = (): TileLayout => ({
  root: {
    direction: "horizontal",
    ratio: 0.5,
    first: { id: "a" },
    second: { direction: "vertical", ratio: 0.5, first: { id: "b" }, second: { id: "c" } },
  },
  focus: "c",
  previous: "b",
});

describe("terminal tiling", () => {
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
});
