import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { createEditorHistory } from "./editor_history";
import { documentKey, type EditorOwner } from "./workspace_drafts";
import { useWorkspaceTabs } from "./use_workspace_tabs";
import { createEditorMemory, initialTabs, moveFile, openFile } from "./editor_tabs";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: async () => {
    throw new Error("Offline");
  },
}));
vi.mock("@/features/app-windows", () => ({}));
vi.mock("@/features/agents/project_repository", () => ({}));
const owner: EditorOwner = {
  scope: JSON.stringify(["alice", "work", "main", "studio"]),
  account: "alice",
  workspaceId: "branch",
  root: "/approved/local",
  viewId: "current",
};
const key = documentKey(owner, "");
const cache = () => localStorage.getItem("misty.device:shell.editor-tabs.v1") ?? "";
beforeEach(() => {
  sessionStorage.clear();
  invoke.mockReset();
});
afterEach(() => sessionStorage.clear());

it("keeps filenames out of durable storage and only reconstructs files in the current authorized index", async () => {
  const current = await createEditorHistory(owner);
  let tabs = initialTabs(["gone.txt", "draft.md", "server.ts"]);
  tabs = moveFile(tabs, "draft.md");
  tabs = openFile(tabs, { relative: "draft.md", preview: true });
  tabs = openFile(tabs, { relative: "server.ts", line: 24, column: 3 });
  current.memory.remember(key, { tabs, explorerWidth: 36 });
  await waitFor(() => expect(cache()).toContain("explorerWidth"));
  for (const value of [
    "server.ts",
    "draft.md",
    "gone.txt",
    "alice",
    "studio",
    owner.root,
    owner.workspaceId,
  ])
    expect(cache()).not.toContain(value);
  sessionStorage.clear();
  // Drop the live in-process device store too. Only the durable cache survives.
  vi.resetModules();
  const { createEditorHistory: restart } = await import("./editor_history");
  const next = await restart(owner);
  expect(next.memory.read(key)).toBeUndefined();
  expect(invoke).not.toHaveBeenCalled();
  invoke.mockResolvedValueOnce([
    { rel: "draft.md", isDir: false },
    { rel: "server.ts", isDir: false },
    { rel: "../gone.txt", isDir: false },
    { rel: "gone.txt", isDir: true },
  ]);
  await next.restore(new AbortController().signal);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("project_file_index", {
    account: "alice",
    path: owner.root,
    workspaceRoot: owner.root,
  });
  expect(next.memory.read(key)).toMatchObject({
    explorerWidth: 36,
    tabs: {
      files: [
        { relative: "draft.md", pinned: true, preview: true },
        { relative: "server.ts", line: 24, column: 3 },
      ],
      active: "server.ts",
      closed: [],
    },
  });
  for (const patch of [
    { workspaceId: "other" },
    { scope: JSON.stringify(["alice", "work", "main", null]) },
    { viewId: "second" },
    { account: "bob" },
    { root: "/other" },
  ]) {
    const separate = await createEditorHistory({ ...owner, ...patch });
    await separate.restore(new AbortController().signal);
    expect(separate.memory.read(separate.key)).toBeUndefined();
  }
  expect(invoke).toHaveBeenCalledTimes(1);
  next.memory.remember(key, { tabs: initialTabs([]) });
  await waitFor(() => expect(cache()).not.toContain("explorerWidth"));
});

it("preserves a new in-memory selection if the restart index finishes late", async () => {
  const current = await createEditorHistory(owner);
  current.memory.remember(key, { tabs: initialTabs(["old.rs"]) });
  await waitFor(() => expect(cache()).toContain("hash"));
  sessionStorage.clear();
  const next = await createEditorHistory(owner);
  let answer!: (value: { rel: string; isDir: boolean }[]) => void;
  invoke.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        answer = resolve;
      }),
  );
  const ctrl = new AbortController();
  const restore = next.restore(ctrl.signal);
  next.memory.remember(key, { tabs: initialTabs(["latest.rs"]) });
  ctrl.abort();
  answer([{ rel: "old.rs", isDir: false }]);
  await restore;
  expect(next.memory.read(key)?.tabs?.active).toBe("latest.rs");
});

it("saves the settled cursor for restart without moving the live editor or writing each keystroke", () => {
  vi.useFakeTimers();
  const memory = createEditorMemory();
  const remember = vi.spyOn(memory, "remember");
  const file = { relative: "main.ts" };
  const hook = renderHook(() => useWorkspaceTabs(key, memory, [], file));
  try {
    remember.mockClear();
    act(() => {
      hook.result.current.navigation.onCursor(5, 3);
      hook.result.current.navigation.onCursor(5, 9);
      vi.advanceTimersByTime(999);
    });
    expect(remember).not.toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(1));
    expect(remember).toHaveBeenCalledOnce();
    expect(memory.read(key)?.tabs?.files[0]).toMatchObject({
      relative: "main.ts",
      line: 5,
      column: 9,
    });
    expect(hook.result.current.active?.line).toBeUndefined();
  } finally {
    hook.unmount();
    vi.useRealTimers();
  }
});

it("reopens the second code pane after a restart, without saving its filenames", async () => {
  const current = await createEditorHistory(owner);
  const tabs = openFile(initialTabs([]), { relative: "server.ts" });
  const split = openFile(initialTabs([]), { relative: "beside.ts", line: 7, column: 2 });
  current.memory.remember(key, { tabs });
  current.memory.remember(key, { split });
  await waitFor(() => expect(cache()).toContain("split"));
  expect(cache()).not.toContain("beside.ts");
  sessionStorage.clear();
  vi.resetModules();
  const { createEditorHistory: restart } = await import("./editor_history");
  const next = await restart(owner);
  invoke.mockResolvedValueOnce([
    { rel: "server.ts", isDir: false },
    { rel: "beside.ts", isDir: false },
  ]);
  await next.restore(new AbortController().signal);
  expect(next.memory.read(key)?.tabs?.active).toBe("server.ts");
  expect(next.memory.read(key)?.split?.files).toMatchObject([{ relative: "beside.ts", line: 7 }]);
});
