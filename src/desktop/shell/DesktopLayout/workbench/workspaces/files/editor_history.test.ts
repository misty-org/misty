import { beforeEach, afterEach, expect, it, vi } from "vitest";
import { createEditorHistory } from "./editor_history";
import { EditorNavigationHistory, locationOf } from "./editor_navigation";
import { initialTabs, openFile, moveFile, closeFiles } from "./editor_tabs";
import { documentKey, type EditorOwner } from "./workspace_drafts";

vi.mock("@/features/app-windows", () => ({}));
vi.mock("@/features/agents/project_repository", () => ({}));
vi.mock("@/native/invoke", () => ({
  invoke: () => {
    throw new Error("No native requests during restore");
  },
}));

const storage = "misty:workspace-editor.v1";
const owner: EditorOwner = {
  account: "alice",
  root: "/approved/trees/change",
  scope: JSON.stringify(["alice", "person", "primary", null]),
  viewId: "view-a",
  workspaceId: "original",
};
const key = documentKey(owner, "");
beforeEach(() => sessionStorage.removeItem(storage));
afterEach(() => {
  vi.restoreAllMocks();
  sessionStorage.removeItem(storage);
});

it("restores pinned editor tabs, preview and recently closed metadata without grants or text", async () => {
  const live = await createEditorHistory(owner);
  let tabs = initialTabs(["src/server.ts", "notes.md", "README.md"]);
  tabs = moveFile(tabs, "README.md");
  tabs = openFile(tabs, { relative: "notes.md", preview: true });
  tabs = openFile(tabs, { relative: "src/server.ts", line: 42, column: 7 });
  tabs = closeFiles(tabs, new Set(["src/server.ts"]));
  tabs = {
    ...tabs,
    files: tabs.files.map((file) => ({
      ...file,
      original: "secret content",
      text: "draft body",
      root: owner.root,
    })),
  };
  const navigation = new EditorNavigationHistory();
  navigation.record(locationOf({ relative: "live-history-only.ts" }));
  live.memory.remember(key, { tabs, navigation });
  live.memory.remember(key, { explorerWidth: 42 });
  live.remember("README.md");
  live.remember("notes.md");
  live.remember("README.md");
  live.flush();
  const raw = sessionStorage.getItem(storage)!;
  expect(raw).toBeTruthy();
  expect(live.memory.read(key)?.navigation).toBe(navigation);
  expect(raw).not.toContain("live-history-only.ts");
  for (const value of ["alice", "person", "original", "secret content", "draft body", owner.root])
    expect(raw).not.toContain(value);
  const restored = await createEditorHistory(owner);
  expect(restored.memory.read(key)).toMatchObject({
    explorerWidth: 42,
    tabs: {
      files: [
        { relative: "README.md", pinned: true },
        { relative: "notes.md", preview: true },
      ],
      active: "notes.md",
      closed: [{ relative: "src/server.ts", line: 42, column: 7 }],
    },
  });
  expect(restored.recent()).toEqual(["README.md", "notes.md"]);
  restored.clearRecent();
  const cleared = await createEditorHistory(owner);
  expect(cleared.recent()).toEqual([]);
  expect(cleared.memory.read(key)?.tabs?.active).toBe("notes.md");
});

it("separates checkout, account, profile, window, space and workspace while preserving each live view", async () => {
  const history = await createEditorHistory(owner);
  history.memory.remember(key, { tabs: initialTabs(["a"]) });
  history.remember("a");
  const duplicate = { ...owner, viewId: "view-b" };
  const next = await createEditorHistory(duplicate);
  next.memory.remember(documentKey(duplicate, ""), { tabs: initialTabs(["b"]) });
  expect((await createEditorHistory(owner)).memory.read(key)?.tabs?.active).toBe("a");
  expect(
    (await createEditorHistory(duplicate)).memory.read(documentKey(duplicate, ""))?.tabs?.active,
  ).toBe("b");
  for (const other of [
    { ...owner, account: "bob", scope: JSON.stringify(["bob", "person", "primary", null]) },
    { ...owner, scope: JSON.stringify(["alice", "work", "primary", null]) },
    { ...owner, scope: JSON.stringify(["alice", "person", "second", null]) },
    { ...owner, scope: JSON.stringify(["alice", "person", "primary", "space"]) },
    { ...owner, scope: "invalid" },
    { ...owner, account: "bob" },
    { ...owner, workspaceId: "second" },
    { ...owner, root: "/approved/trees/other" },
  ]) {
    const isolated = await createEditorHistory(other);
    expect(isolated.recent()).toEqual([]);
    expect(isolated.memory.read(documentKey(other, ""))).toBeUndefined();
    expect(history.memory.read(documentKey(other, ""))).toBeUndefined();
  }
});

it("rejects traversal, control characters and absolute paths in stored state; preserves a valid active tab beyond the limit", async () => {
  const memory = await createEditorHistory(owner);
  const invalid = [
    ".git/HEAD",
    "a/../b",
    "..",
    "C:\\foo",
    "/outside",
    "a:\u0000",
    "a\nb",
    "https://host/a",
  ];
  for (const path of invalid) memory.remember(path);
  const files = [...invalid, ...Array.from({ length: 72 }, (_, i) => "file-" + i)];
  memory.memory.remember(key, { tabs: initialTabs(files, undefined, { relative: "file-66" }) });
  const restored = await createEditorHistory(owner);
  expect(restored.recent()).toEqual([]);
  const tabs = restored.memory.read(key)!.tabs!;
  expect(tabs.files).toHaveLength(48);
  expect(tabs.files.some(({ relative }) => invalid.includes(relative))).toBe(false);
  expect(tabs.active).toBe("file-66");
  expect(tabs.files.some(({ relative }) => relative === tabs.active)).toBe(true);
});

it("ignores malformed cache and remains functional when storage is full", async () => {
  sessionStorage.setItem(storage, "invalid");
  const history = await createEditorHistory(owner);
  vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
    throw new Error("quota");
  });
  history.remember("a");
  expect(history.recent()).toEqual(["a"]);
  history.memory.remember(key, { tabs: initialTabs(["a"]) });
  expect(history.memory.read(key)?.tabs?.active).toBe("a");
});
