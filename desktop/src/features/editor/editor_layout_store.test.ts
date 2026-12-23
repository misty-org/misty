import { describe, expect, it } from "vitest";
import {
  blockSideOf,
  createDefaultEditorLayout,
  EDITOR_LAYOUT_PRESETS,
  matchingPresetName,
  moveBlockInAreas,
  removeBlockFromAreas,
} from "./editor_layout_store";

describe("editor_layout_store", () => {
  it("matches all five layout presets", () => {
    expect(matchingPresetName(EDITOR_LAYOUT_PRESETS["Editor only"])).toBe("Editor only");
    expect(matchingPresetName(EDITOR_LAYOUT_PRESETS["With agent"])).toBe("With agent");
    expect(matchingPresetName(EDITOR_LAYOUT_PRESETS.Review)).toBe("Review");
    expect(matchingPresetName(EDITOR_LAYOUT_PRESETS.Git)).toBe("Git");
    expect(matchingPresetName(EDITOR_LAYOUT_PRESETS.Everything)).toBe("Everything");
  });

  it("moves blocks between areas and reorders relative to siblings", () => {
    const start = createDefaultEditorLayout().areas;
    expect(blockSideOf(start, "terminal")).toBe("bottom");

    const moved = moveBlockInAreas(start, "terminal", "right", "agent", true);
    expect(moved.bottom).toEqual([]);
    expect(moved.right).toEqual(["terminal", "agent"]);
    expect(matchingPresetName(moved)).toBeNull();

    const removed = removeBlockFromAreas(moved, "terminal");
    expect(removed.right).toEqual(["agent"]);
  });
});
