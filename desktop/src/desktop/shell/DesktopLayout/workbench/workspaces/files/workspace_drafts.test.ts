import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  documentKey,
  editFile,
  saveFile,
  saveAllFiles,
  useWorkspaceDrafts,
  changeOnDisk,
  discardFile,
  onFileSaved,
  pendingPaths,
  type EditorOwner,
} from "./workspace_drafts";
import {
  workspaceViewHasUnsavedChanges,
  setWorkspaceFileDirty,
  reserveMistyUpdate,
} from "@/features/app-windows/recovery/unsaved_changes";

import { RemoteHostOfflineError, useSshHealthStore } from "@/features/remote-projects";

const local = vi.hoisted(() => ({ invoke: vi.fn(), chatDirty: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));
vi.mock("@/features/agents/project_repository", () => ({ isChatEditorDirty: local.chatDirty }));
vi.mock(
  "@/features/app-windows",
  async () => await import("@/features/app-windows/recovery/unsaved_changes"),
);

const owner: EditorOwner = {
  account: "alice",
  scope: "alice-window",
  workspaceId: "workspace",
  viewId: "view-a",
  root: "/approved/worktree",
};
const peer = { ...owner, viewId: "view-b" };
const path = "src/a.ts";
const draft = (who = owner) => useWorkspaceDrafts.getState().drafts.get(documentKey(who, path));
beforeEach(() => {
  local.invoke.mockReset().mockResolvedValue(undefined);
  local.chatDirty.mockReset().mockReturnValue(false);
});
afterEach(async () => {
  for (const item of useWorkspaceDrafts.getState().drafts.values())
    discardFile(item.owner, item.relative);
  await Promise.resolve();
});

it("writes the expected snapshot only on Save and preserves the checkout's CRLF convention", async () => {
  editFile(owner, path, "x\r\ny", "edited\ny");
  expect(workspaceViewHasUnsavedChanges(owner.viewId)).toBe(true);
  expect(() => reserveMistyUpdate()).toThrow();
  expect(local.invoke).not.toHaveBeenCalledWith("project_write_file", expect.anything());
  await expect(saveFile(owner, path)).resolves.toBe("edited\r\ny");
  expect(local.invoke).toHaveBeenCalledWith("project_write_file", {
    account: "alice",
    workspaceRoot: owner.root,
    path: owner.root + "/" + path,
    expected: "x\r\ny",
    content: "edited\r\ny",
  });
  expect(workspaceViewHasUnsavedChanges(owner.viewId)).toBe(false);
  expect(draft()).toBeUndefined();
});

it("shares one draft between Work and Editor, and with nobody else", async () => {
  const savedInWork = vi.fn();
  const stop = onFileSaved(owner, path, savedInWork);
  expect(documentKey(owner, path)).toBe(documentKey(peer, path));
  expect(documentKey(owner, "")).not.toBe(documentKey(peer, ""));
  editFile(owner, path, "old", "a");
  editFile(peer, path, "old", "b");
  const { drafts } = useWorkspaceDrafts.getState();
  expect(pendingPaths(drafts, peer)).toEqual([path]);
  expect(pendingPaths(drafts, { ...owner, account: "other" })).toEqual([]);
  expect(pendingPaths(drafts, { ...owner, scope: "other-window" })).toEqual([]);
  expect(draft()?.text).toBe("b");
  await saveFile(peer, path);
  expect(savedInWork).toHaveBeenCalledWith("b");
  expect(workspaceViewHasUnsavedChanges(owner.viewId)).toBe(false);
  editFile(peer, path, "b", "c");
  expect(discardFile(owner, path)).toBe(true);
  expect(draft(peer)).toBeUndefined();
  await vi.waitFor(() =>
    expect(local.invoke).toHaveBeenCalledWith("project_workspace_dirty", { dirty: false }),
  );
  stop();
});

it("keeps a draft when disk contents changed and does not clear a dirty chat editor", async () => {
  local.chatDirty.mockReturnValue(true);
  editFile(owner, path, "old", "draft");
  await saveFile(owner, path);
  expect(draft()?.error).toMatch(/chat editor/);
  expect(local.invoke).not.toHaveBeenCalledWith("project_write_file", expect.anything());
  local.chatDirty.mockReturnValue(false);
  local.invoke.mockImplementation(async (command: string) => {
    if (command === "project_write_file") throw new Error("changed on disk");
  });
  await saveFile(owner, path);
  expect(draft()).toMatchObject({
    original: "old",
    text: "draft",
    saving: false,
    error: "changed on disk",
  });
  expect(workspaceViewHasUnsavedChanges(owner.viewId)).toBe(true);
});

it("preserves edits typed while a save is pending and rejects duplicate saves", async () => {
  let finish!: () => void;
  local.invoke.mockImplementation(async (command: string) => {
    if (command === "project_write_file")
      await new Promise<void>((resolve) => {
        finish = resolve;
      });
  });
  editFile(owner, path, "old", "one");
  const saving = saveFile(owner, path);
  editFile(owner, path, "old", "two");
  expect(discardFile(owner, path)).toBe(false);
  await saveFile(owner, path);
  finish();
  await saving;
  expect(draft()).toMatchObject({ original: "one", text: "two", saving: false });
  expect(local.invoke.mock.calls.filter(([name]) => name === "project_write_file")).toHaveLength(1);
});

it("Save all writes what was there when it began, and never another workspace's drafts", async () => {
  editFile(owner, path, "a", "A");
  editFile(owner, "b.ts", "b", "B");
  const other = { ...owner, workspaceId: "other" };
  editFile(other, "c.ts", "c", "C");
  editFile(owner, "d.ts", "d", "D");
  local.invoke.mockImplementation(async (operation: string, payload: { path?: string }) => {
    if (operation !== "project_write_file") return;
    if (payload.path?.endsWith("d.ts")) throw new Error("Changed on disk");
    editFile(owner, "b.ts", "b", "newer");
  });
  await expect(saveAllFiles(owner)).resolves.toEqual(["d.ts"]);
  const saved = local.invoke.mock.calls.filter(([command]) => command === "project_write_file");
  expect(saved.map(([, args]) => args.content)).toEqual(["A", "D"]);
  const drafts = useWorkspaceDrafts.getState().drafts;
  expect(drafts.get(documentKey(owner, "b.ts"))?.text).toBe("newer");
  expect(drafts.get(documentKey(other, "c.ts"))?.text).toBe("C");
  expect(drafts.get(documentKey(owner, "d.ts"))?.error).toBe("Changed on disk");
});

it("reports a single native dirty flag across workflows and Workbench files", async () => {
  const id = "workflow:private";
  const changes = () => local.invoke.mock.calls.filter(([op]) => op === "project_workspace_dirty");
  try {
    setWorkspaceFileDirty(id, "workflow-view", true);
    await vi.waitFor(() =>
      expect(changes().at(-1)).toEqual(["project_workspace_dirty", { dirty: true }]),
    );
    editFile(owner, path, "before", "after");
    await saveFile(owner, path);
    expect(workspaceViewHasUnsavedChanges(owner.viewId)).toBe(false);
    expect(workspaceViewHasUnsavedChanges("workflow-view")).toBe(true);
    expect(changes()).toEqual([["project_workspace_dirty", { dirty: true }]]);
    expect(() => reserveMistyUpdate()).toThrow();
  } finally {
    setWorkspaceFileDirty(id, "workflow-view", false);
  }
  await vi.waitFor(() =>
    expect(changes().at(-1)).toEqual(["project_workspace_dirty", { dirty: false }]),
  );
});

it("changes the disk without saving the rest of the draft", async () => {
  let disk = "one\r\nagent\r\nthree\r\n";
  local.invoke.mockImplementation(
    async (command: string, args: { expected: string; content: string }) => {
      if (command === "project_read_file")
        return { kind: "text", text: disk, size: disk.length, mtimeMs: 0, truncated: false };
      if (command !== "project_write_file") return;
      expect(args.expected).toBe(disk);
      disk = args.content;
    },
  );
  const typed = "one\nagent\nthree\ntyped\n";
  editFile(owner, path, disk, typed);
  await changeOnDisk(owner, path, typed, typed.replace("agent", "two"));
  expect(disk).toBe("one\r\ntwo\r\nthree\r\n");
  expect(draft()).toMatchObject({ original: disk, text: "one\ntwo\nthree\ntyped\n" });
});

it("saves what waited for its own computer once that is back, and nothing else", async () => {
  const far = { ...owner, root: "ssh:box:/srv/site" };
  const other = { ...owner, root: "ssh:other:/srv/site" };
  const online = (names: string[]) =>
    useSshHealthStore.setState({ remotes: new Map(names.map((name) => [name, { online: true }])) });
  online([]);
  local.invoke.mockRejectedValue(new RemoteHostOfflineError("box"));
  for (const who of [far, other]) {
    editFile(who, path, "before", "after");
    await saveFile(who, path);
  }
  expect(draft(far)).toMatchObject({ text: "after", waitingOffline: true, original: "before" });
  // Typed while it is away, and another file that was never asked to be saved.
  editFile(far, path, "before", "after more");
  editFile(far, "src/b.ts", "before", "typed");

  local.invoke.mockReset().mockResolvedValue(undefined);
  online(["box"]);
  await vi.waitFor(() => expect(draft(far)).toBeUndefined());
  const writes = local.invoke.mock.calls.filter(([command]) => command === "project_write_file");
  expect(writes).toHaveLength(1);
  expect(writes[0]![1]).toMatchObject({ expected: "before", content: "after more" });
  expect(draft(other)).toMatchObject({ waitingOffline: true });

  // It changed there in the meantime: the edits stay, and nothing is overwritten.
  local.invoke.mockRejectedValue("File changed on disk since it was opened.");
  online(["other"]);
  await vi.waitFor(() => expect(draft(other)?.error).toContain("changed on disk"));
  expect(draft(other)).toMatchObject({ text: "after", waitingOffline: false });
});
