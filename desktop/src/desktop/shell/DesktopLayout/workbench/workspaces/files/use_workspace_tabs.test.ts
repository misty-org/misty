import { act, renderHook } from "@testing-library/react";
import { expect, it } from "vitest";
import { createEditorMemory, initialTabs, openFile } from "./editor_tabs";
import { useWorkspaceTabs } from "./use_workspace_tabs";

const none: readonly string[] = [];
const saved = () => {
  const memory = createEditorMemory();
  const tabs = openFile(openFile(initialTabs([]), { relative: "a.ts" }), { relative: "b.ts" });
  memory.remember("repo", { tabs });
  return memory;
};

it("takes the saved tabs when they arrive after the page, and never saves over them", () => {
  const memory = saved();
  type Props = { key: string; memory?: ReturnType<typeof createEditorMemory> };
  const view = renderHook(({ key, memory }: Props) => useWorkspaceTabs(key, memory, none), {
    initialProps: { key: "" } as Props,
  });
  expect(view.result.current.tabs.files).toEqual([]);
  view.rerender({ key: "repo", memory });
  expect(view.result.current.tabs.files.map((file) => file.relative)).toEqual(["a.ts", "b.ts"]);
  expect(view.result.current.tabs.active).toBe("b.ts");
  expect(memory.read("repo")?.tabs?.files).toHaveLength(2);
});

it("keeps the open tabs while the same memory is handed over again", () => {
  const memory = saved();
  const view = renderHook(() => useWorkspaceTabs("repo", memory, none));
  act(() => view.result.current.open({ relative: "c.ts" }));
  view.rerender();
  expect(view.result.current.tabs.active).toBe("c.ts");
  expect(view.result.current.tabs.files).toHaveLength(3);
});
