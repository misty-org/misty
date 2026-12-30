import { it, expect } from "vitest";
import { closeFiles, initialTabs, moveFile, openFile, createEditorMemory } from "./editor_tabs";

it("partitions pinned tabs, keeps the most recently closed file first and merges surviving drafts", () => {
  let state = initialTabs(["a", "b", "c", "d"]);
  state = moveFile(state, "b");
  state = moveFile(state, "d", 0);
  expect(state.files.map((tab) => tab.relative)).toEqual(["b", "d", "a", "c"]);
  state = moveFile(state, "b", 3);
  expect(state.files[0]?.relative).toBe("b");
  state = openFile(state, { relative: "d", line: 7, preview: true });
  state = closeFiles(state, new Set(["d", "c", "a"]));
  expect(state.active).toBe("b");
  expect(state.closed[0]).toMatchObject({ relative: "d", line: 7, preview: true });
  const recovered = initialTabs(["c"], state);
  expect(recovered.files.map((tab) => tab.relative)).toEqual(["b", "c"]);
  expect(recovered.closed.some((tab) => tab.relative === "c")).toBe(false);
});

it("holds navigation metadata in one owner only and honors explicit Quick Open targets", () => {
  const memory = createEditorMemory();
  memory.remember("one", { tabs: initialTabs(["a", "b"]) });
  memory.remember("one", { explorerWidth: 47 });
  expect(memory.read("one")?.explorerWidth).toBe(47);
  const requested = initialTabs([], memory.read("one")?.tabs, { relative: "b", line: 12 });
  expect(requested.active).toBe("b");
  expect(requested.files[1]?.line).toBe(12);
  expect(memory.read("two")).toBeUndefined();
  memory.remember("two", { tabs: initialTabs([]) });
  expect(memory.read("one")).toBeUndefined();
  expect(memory.read("two")?.explorerWidth).toBeUndefined();
});
