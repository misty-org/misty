// Adapted from Orca remap-open-editor-tabs-for-path-change.test.ts (298e0587).
// MIT, Copyright (c) 2026 Lovecast Inc.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createEditorHistory } from "./editor_history";
import { EditorNavigationHistory, locationOf } from "./editor_navigation";
import {
  beginEditorPathMove,
  movingPath,
  remapOpenEditorTabs,
  retargetHistories,
  sameCheckout,
  trackEditorHistory,
} from "./editor_path_move";
import { closeFiles, initialTabs, moveFile, openFile } from "./editor_tabs";
import { documentKey, type EditorOwner } from "./workspace_drafts";

vi.mock("@/features/app-windows", () => ({}));
vi.mock("@/features/agents/project_repository", () => ({}));
vi.mock("@/native/invoke", () => ({
  invoke: () => Promise.resolve(null),
}));

const owner: EditorOwner = {
  account: "alice",
  root: "/work/repo",
  scope: JSON.stringify(["alice", "person", "primary", "space-1"]),
  viewId: "view-1",
  workspaceId: "ws-1",
};

beforeEach(() => sessionStorage.clear());
afterEach(() => {
  vi.restoreAllMocks();
  sessionStorage.clear();
});

it("remaps open tabs, folder descendants, closed tabs without duplicates, and preview compatibility", () => {
  let tabs = initialTabs(["docs/notes.md", "docs/sub/code.ts", "archive/notes.md"]);
  tabs = moveFile(tabs, "docs/notes.md");
  tabs = openFile(tabs, { relative: "docs/notes.md", preview: true });
  tabs = closeFiles(tabs, new Set(["archive/notes.md"]));

  // Moving folder docs -> archive preserves preview on markdown and dedupes stale closed entry
  const movedFolder = remapOpenEditorTabs(tabs, [{ from: "docs", to: "archive" }]);
  expect(movedFolder.files).toEqual([
    expect.objectContaining({ relative: "archive/notes.md", pinned: true, preview: true }),
    expect.objectContaining({ relative: "archive/sub/code.ts" }),
  ]);
  expect(movedFolder.active).toBe("archive/notes.md");
  expect(movedFolder.closed).toEqual([]);

  // Renaming markdown to incompatible extension drops preview mode
  const renamedExt = remapOpenEditorTabs(movedFolder, [
    { from: "archive/notes.md", to: "archive/notes.txt" },
  ]);
  expect(renamedExt.files[0]).toMatchObject({
    relative: "archive/notes.txt",
    pinned: true,
    preview: false,
  });
  expect(renamedExt.active).toBe("archive/notes.txt");
});

it("remaps navigation history, recent files, and recovery snapshots only in the same checkout", async () => {
  const sameView = { ...owner, viewId: "view-2" };
  const otherWorkspace = { ...owner, workspaceId: "ws-2" };
  const otherAccount = { ...owner, account: "bob" };
  const otherRoot = { ...owner, root: "/work/other" };

  expect(sameCheckout(owner, sameView)).toBe(true);
  expect(sameCheckout(owner, otherWorkspace)).toBe(false);
  expect(sameCheckout(owner, otherAccount)).toBe(false);
  expect(sameCheckout(owner, otherRoot)).toBe(false);

  const hist = await createEditorHistory(owner);
  const foreign = await createEditorHistory(otherWorkspace);
  const stopOwn = trackEditorHistory(owner, hist.retarget);
  const stopForeign = trackEditorHistory(otherWorkspace, foreign.retarget);
  try {
    const nav = new EditorNavigationHistory();
    nav.record(locationOf({ relative: "src/guide.md", preview: true }));
    nav.record(locationOf({ relative: "src/app.ts", line: 12, column: 4 }), true);

    const key = documentKey(owner, "");
    const foreignKey = documentKey(otherWorkspace, "");
    hist.memory.remember(key, {
      tabs: initialTabs(["src/guide.md", "src/app.ts"]),
      navigation: nav,
    });
    hist.remember("src/guide.md");
    hist.remember("src/app.ts");

    foreign.memory.remember(foreignKey, { tabs: initialTabs(["src/app.ts"]) });
    foreign.remember("src/app.ts");

    retargetHistories(owner, [
      { from: "src/guide.md", to: "src/guide.txt" },
      { from: "src/app.ts", to: "lib/app.ts" },
    ]);

    expect(hist.recent()).toEqual(["lib/app.ts", "src/guide.txt"]);
    expect(hist.memory.read(key)?.tabs?.files.map((f) => f.relative)).toEqual([
      "src/guide.txt",
      "lib/app.ts",
    ]);
    expect(nav.current?.relative).toBe("lib/app.ts");
    const back = nav.step("back");
    expect(back).toMatchObject({ relative: "src/guide.txt", preview: false });

    // Foreign checkout is completely untouched
    expect(foreign.recent()).toEqual(["src/app.ts"]);
    expect(foreign.memory.read(foreignKey)?.tabs?.files.map((f) => f.relative)).toEqual([
      "src/app.ts",
    ]);
  } finally {
    stopOwn();
    stopForeign();
  }
});

it("tracks in-flight move paths including descendants and releases on settle", () => {
  const release = beginEditorPathMove(["/work/repo/src", "/work/repo/lib"]);
  expect(movingPath("/work/repo/src")).toBe(true);
  expect(movingPath("/work/repo/src/nested/file.ts")).toBe(true);
  expect(movingPath("/work/repo/lib/file.ts")).toBe(true);
  expect(movingPath("/work/repo/other/file.ts")).toBe(false);
  release();
  expect(movingPath("/work/repo/src/nested/file.ts")).toBe(false);
});

it("leaves tabs unchanged when a move would collide with an already-open destination tab", () => {
  const tabs = initialTabs(["a.ts", "b.ts"]);
  const next = remapOpenEditorTabs(tabs, [{ from: "a.ts", to: "b.ts" }]);
  expect(next).toBe(tabs);
  expect(next.files).toHaveLength(2);
});

it("does not double-remap shared sessionStorage snapshots across sibling views", async () => {
  sessionStorage.clear();
  const ownerA = { ...owner, viewId: "view-a" };
  const ownerB = { ...owner, viewId: "view-b" };
  const histA = await createEditorHistory(ownerA);
  const histB = await createEditorHistory(ownerB);
  const stopA = trackEditorHistory(ownerA, histA.retarget);
  const stopB = trackEditorHistory(ownerB, histB.retarget);
  try {
    histA.memory.remember(histA.key, { tabs: initialTabs(["a.ts"]) });
    histB.memory.remember(histB.key, { tabs: initialTabs(["c.ts"]) });
    histA.remember("a.ts");
    const remapped = new WeakSet<object>();
    retargetHistories(
      ownerA,
      [
        { from: "a.ts", to: "b.ts" },
        { from: "b.ts", to: "z.ts" },
      ],
      remapped,
    );
    expect(histA.recent()).toEqual(["b.ts"]);
    expect(histA.memory.read(histA.key)?.tabs?.files.map((f) => f.relative)).toEqual(["b.ts"]);
  } finally {
    stopA();
    stopB();
  }
});
