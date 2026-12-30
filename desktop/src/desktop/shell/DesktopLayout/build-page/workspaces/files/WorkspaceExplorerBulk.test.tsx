import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { confirmAction } from "@/shared/lib/confirm_action";
import { prepareExplorerMove } from "./file_explorer_move";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { editFile, useWorkspaceDrafts } from "./workspace_drafts";
import { prepareExplorerBatch, useExplorerMutations } from "./use_explorer_mutations";
import { createFileHistory } from "./file_explorer_undo";
import { WorkspaceFiles } from "./WorkspaceFiles";

const local = vi.hoisted(() => ({
  invoke: vi.fn(),
  read: vi.fn(),
  dirty: vi.fn(),
  dirtyChildren: vi.fn(),
  source: undefined as unknown,
}));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: vi.fn() }));
vi.mock("@/desktop/shell/DesktopLayout/search/search_store", () => ({
  useSearchDialog: { getState: () => ({ setOpen: vi.fn() }) },
}));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));
vi.mock("@/features/app-windows", () => ({
  setWorkspaceFileDirty: () => {},
  useWorkspaceViewFocused: () => true,
  useSpaceWindowStore: { subscribe: () => () => {} },
}));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/shortcuts", () => ({ useShortcutLabel: () => "" }));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: local.dirty,
  hasPendingChatEditsIn: local.dirtyChildren,
  isHtmlFile: () => false,
  isMarkdownFile: (path: string) => /\.(md|mdx|markdown)$/i.test(path),
  WorkspaceSourcePreview: ({ binding }: { binding: { text: string } }) => (
    <span>{binding.text}</span>
  ),
}));
vi.mock("./workspace_file_target", () => ({ useFileTarget: { getState: () => local } }));

const owner = {
  scope: JSON.stringify(["alice", "person", "window", "space"]),
  workspaceId: "project",
  viewId: "view",
  account: "alice",
  root: "/work/checkout",
};
const source = () => ({ ...owner, id: owner.workspaceId });
const file = { name: "file.txt", isDir: false, mutationRevision: "revision" };
const folder = { name: "src", isDir: true, mutationRevision: "directory" };
const second = { ...file, name: "next.txt", mutationRevision: "next" };
const third = { ...file, name: "other.txt", mutationRevision: "last" };
const command = "project_workspace_mutate";
const calls = () => local.invoke.mock.calls.filter(([id]) => id === command);
const read = async (id: string, { path }: { path: string }) => {
  if (id === "project_list_dir")
    return path === owner.root ? [file, folder, second, third] : [{ ...file, name: "child.txt" }];
  if (id === "project_read_file")
    return { kind: "text", text: "File contents", truncated: false, size: 13 };
  if (id !== command) throw Error("Unexpected call: " + id);
};
const renderExplorer = (target?: string) =>
  render(
    <WorkspaceFiles
      {...owner}
      name="Demo"
      target={target ? { relative: target } : undefined}
      onRead={local.read}
      onClose={vi.fn()}
    />,
  );
beforeEach(() => {
  vi.resetAllMocks();
  local.source = source();
  local.invoke.mockImplementation(read);
});
afterEach(() => {
  cleanup();
  useWorkspaceDrafts.setState({ drafts: new Map() });
});

const row = async (name: string) => screen.findByRole("button", { name });
async function selectAll() {
  renderExplorer();
  const first = await row("Open file.txt");
  act(() => first.focus());
  fireEvent.keyDown(first, {
    key: "a",
    ...(/mac/i.test(navigator.platform || navigator.userAgent)
      ? { metaKey: true }
      : { ctrlKey: true }),
  });
  await screen.findByText("4 selected");
  expect(local.read).not.toHaveBeenCalled();
}
async function reviewTrash() {
  await selectAll();
  const target = await row("Open file.txt");
  act(() => target.focus());
  fireEvent.keyDown(target, { key: "Delete" });
  return screen.findByRole("alertdialog");
}
function submit(dialog: HTMLElement) {
  fireEvent.click(within(dialog).getByRole("button", { name: "Move to Trash" }));
}

it("reviews the full set, permits cancellation, then writes in displayed order with exact receipts", async () => {
  const dialog = await reviewTrash();
  expect(within(dialog).getByText("src/")).toBeTruthy();
  expect(within(dialog).getByText("next.txt")).toBeTruthy();
  expect(calls()).toEqual([]);
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(calls()).toEqual([]);
  const target = await row("Open file.txt");
  act(() => target.focus());
  fireEvent.keyDown(target, { key: "Delete" });
  submit(await screen.findByRole("alertdialog"));
  await waitFor(() => expect(calls()).toHaveLength(4));
  expect(calls()).toEqual(
    [folder, file, second, third].map((item) => [
      command,
      {
        account: owner.account,
        workspaceRoot: owner.root,
        request: { action: "trash", relative: item.name, expected: item.mutationRevision },
      },
    ]),
  );
  expect(screen.queryByRole("alertdialog")).toBeNull();
});
it.each(["source", "different view", "checkout", "dirty", "chat", "nested chat", "disk"])(
  "rechecks %s before the first write",
  async (reason) => {
    const dialog = await reviewTrash();
    if (reason === "source") local.source = source();
    if (reason === "different view") local.source = { ...source(), viewId: "different" };
    if (reason === "checkout") act(() => checkoutChanged(owner.root));
    if (reason === "chat")
      local.dirty.mockImplementation((name: string) => name.endsWith("other.txt"));
    if (reason === "nested chat")
      local.dirtyChildren.mockImplementation((name: string) => name.endsWith("src"));
    if (reason === "dirty")
      act(() => {
        editFile({ ...owner, viewId: "hidden" }, "src/child.txt", "old", "new");
      });
    if (reason === "disk")
      local.invoke.mockImplementation(async (id, args) =>
        id === "project_list_dir"
          ? [file, folder, second, { ...third, mutationRevision: "new" }]
          : read(id, args),
      );
    submit(dialog);
    await within(dialog).findByRole("alert");
    expect(calls()).toEqual([]);
    expect(
      within(dialog).getByRole("button", { name: "Move to Trash" }).hasAttribute("disabled"),
    ).toBe(true);
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  },
);
it("stops on uncertain failure, reports only confirmed changes and never retries", async () => {
  const dialog = await reviewTrash();
  local.invoke.mockImplementation(async (id, args) => {
    if (id === command && calls().length === 2) throw Error("private error");
    return read(id, args);
  });
  submit(dialog);
  const message = await within(dialog).findByRole("alert");
  expect(message.textContent).toContain("1 of 4 changes confirmed");
  expect(message.textContent).not.toContain("private error");
  submit(dialog);
  expect(calls()).toHaveLength(2);
});
const entries = [file, second].map((row) => ({
  relative: row.name,
  isDir: false,
  expected: row.mutationRevision,
}));
function runner() {
  const history = createFileHistory();
  const open = vi.fn();
  renderHook(() => useExplorerMutations(owner, { files: [], closed: [] }, open, 0, history));
  return {
    prepare: prepareExplorerBatch(owner, 0, history, open),
    move: prepareExplorerMove(owner, 0, history),
    open,
    history,
  };
}
it("rejects a second write if the workspace loses focus during the first", async () => {
  const { prepare } = runner();
  local.invoke.mockImplementation(async (id, args) => {
    if (id === command) local.source = undefined;
    return read(id, args);
  });
  const go = prepare("duplicate", entries);
  await expect(go()).rejects.toThrow("1 of 2 changes confirmed");
  local.source = source();
  await expect(go()).rejects.toThrow("workspace changed");
  expect(calls()).toHaveLength(1);
});
it("trashes only the selected parent, checking child evidence and dropping undo history", async () => {
  const { prepare, history } = runner();
  history.commitFileExplorerOp(0, { undo: vi.fn(), redo: vi.fn() });
  const go = prepare("trash", [
    { relative: "src/child.txt", expected: "revision", isDir: false },
    { relative: "src", expected: "directory", isDir: true },
  ]);
  await go();
  expect(history.snapshot()).toBe(0);
  expect(calls()).toEqual([
    [
      command,
      {
        account: owner.account,
        workspaceRoot: owner.root,
        request: { action: "trash", relative: "src", expected: "directory" },
      },
    ],
  ]);
  await expect(go()).rejects.toThrow();
  expect(calls()).toHaveLength(1);
});
it("uses saved versions for reviewed duplicates without overwriting editor buffers", async () => {
  const { prepare } = runner();
  act(() => {
    editFile(owner, file.name, "old", "new");
  });
  await prepare("duplicate", entries)();
  expect(calls().map((args) => args[1].request)).toEqual(
    entries.map(({ relative, expected }) => ({ action: "duplicate", relative, expected })),
  );
  expect(useWorkspaceDrafts.getState().drafts.size).toBe(1);
});
it("guards clipboard, open and write limits before doing anything", async () => {
  const { prepare, open } = runner();
  const clipboard = vi.fn().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: clipboard },
  });
  try {
    await prepare("copyRelative", entries)();
    await prepare("copyAbsolute", entries)();
    expect(clipboard.mock.calls).toEqual([
      ["file.txt\nnext.txt"],
      ["/work/checkout/file.txt\n/work/checkout/next.txt"],
    ]);
    await prepare("open", entries)();
    expect(open.mock.calls).toEqual([[{ relative: "file.txt" }], [{ relative: "next.txt" }]]);
    for (const relative of ["../x", "/x", ".git", "secret\nname"])
      await expect(prepare("copyRelative", [{ relative, isDir: false }])()).rejects.toThrow();
    await expect(prepare("trash", Array(51).fill(entries[0]))()).rejects.toThrow(/50/);
    await expect(prepare("open", Array(21).fill(entries[0]))()).rejects.toThrow(/20/);
    await expect(prepare("trash", [{ relative: "file.txt", isDir: false }])()).rejects.toThrow();
    await expect(
      prepare("trash", [entries[0]!, { ...entries[0]!, relative: "FILE.TXT" }])(),
    ).rejects.toThrow();
    expect(clipboard).toHaveBeenCalledTimes(2);
    expect(open).toHaveBeenCalledTimes(2);
    expect(calls()).toHaveLength(0);
  } finally {
    Reflect.deleteProperty(navigator, "clipboard");
  }
});

it("issues a reviewed multi-move, then undoes and redoes each path with fresh receipts", async () => {
  const { move, history } = runner();
  local.invoke.mockImplementation(async (id, args) =>
    id === command
      ? {
          revisions:
            calls().length === 1 ? ["moved-file", "moved-next"] : ["replay-" + calls().length],
          error: null,
        }
      : read(id, args),
  );
  const submit = move(entries);
  await submit("src", "directory");
  await expect(submit("src", "directory")).rejects.toThrow(/new selection/);
  expect(calls()[0]![1].request).toEqual({
    action: "move",
    destination: "src",
    destinationExpected: "directory",
    items: [
      { relative: "file.txt", expected: "revision" },
      { relative: "next.txt", expected: "next" },
    ],
  });
  expect(await history.undoFileExplorer()).toBe(true);
  expect(calls()[1]![1].request).toEqual({
    action: "move",
    destination: "",
    items: [{ relative: "src/next.txt", expected: "moved-next" }],
  });
  expect(await history.redoFileExplorer()).toBe(true);
  expect(calls()[2]![1].request).toEqual({
    action: "move",
    destination: "src",
    destinationExpected: "directory",
    items: [{ relative: "next.txt", expected: "replay-2" }],
  });
});

it("blocks stale, conflicting, nested and dirty paths before a move", async () => {
  const { move } = runner();
  const dir = { relative: "src", isDir: true, expected: "directory" };
  await expect(move(entries)("src", "stale")).rejects.toThrow(/changed/);
  await expect(move([dir])("src/sub", "unused")).rejects.toThrow(/itself/);
  await expect(move(entries)("../unsafe", "unused")).rejects.toThrow(/inside/);
  await expect(move([entries[0]!, entries[0]!])("src", "directory")).rejects.toThrow(/changed/);
  await expect(move(entries)("")).rejects.toThrow(/different folder/);
  act(() => {
    editFile(owner, "src/next.txt", "old", "new");
  });
  await expect(move(entries)("src", "directory")).rejects.toThrow(/close/);
  expect(calls()).toHaveLength(0);
  useWorkspaceDrafts.setState({ drafts: new Map() });
  local.invoke.mockImplementation(async (id, args) =>
    id === "project_list_dir" && args.path.endsWith("/src") ? [second] : read(id, args),
  );
  await expect(move(entries)("src", "directory")).rejects.toThrow(/already exists/);
  const submit = move(entries);
  local.source = source();
  await expect(submit("src", "directory")).rejects.toThrow(/workspace changed/);
  expect(calls()).toHaveLength(0);
});

it("reports partially completed moves, preserves their undo and masks unrelated errors", async () => {
  const { move, history } = runner();
  local.invoke.mockImplementation(async (id, args) =>
    id === command ? { revisions: ["first"], error: "private details" } : read(id, args),
  );
  const submit = move(entries);
  await expect(submit("src", "directory")).rejects.toThrow(
    /^1 of 2 moves confirmed\. Couldn’t change/,
  );
  expect(calls()).toHaveLength(1);
  expect(history.fileExplorerHasUndo()).toBe(true);
});

it("records text Trash receipts individually, requires redo confirmation and rotates the token", async () => {
  const { prepare, history } = runner();
  local.invoke.mockImplementation(async (id, args) =>
    id === command ? "token-" + calls().length : read(id, args),
  );
  await prepare("trash", entries)();
  expect(await history.undoFileExplorer()).toBe(true);
  expect(calls()[2]![1].request).toEqual({
    action: "restoreTrash",
    relative: "next.txt",
    receipt: "token-2",
  });
  vi.mocked(confirmAction).mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  expect(await history.redoFileExplorer()).toBe(false);
  expect(history.fileExplorerHasRedo()).toBe(true);
  expect(calls()).toHaveLength(3);
  expect(await history.redoFileExplorer()).toBe(true);
  expect(calls()[3]![1].request).toEqual({
    action: "redoTrash",
    relative: "next.txt",
    expected: "token-3",
    receipt: "token-2",
  });
  expect(await history.undoFileExplorer()).toBe(true);
  expect(calls()[4]![1].request).toEqual({
    action: "restoreTrash",
    relative: "next.txt",
    receipt: "token-4",
  });
  act(() => {
    editFile(owner, "file.txt", "old", "new");
  });
  await expect(history.undoFileExplorer()).rejects.toThrow(/Save/);
  expect(calls()).toHaveLength(5);
});

it("duplicates a selected folder only once even with a selected child", async () => {
  const { prepare } = runner();
  await prepare("duplicate", [
    { relative: "src", isDir: true, expected: "directory" },
    { relative: "src/child.txt", expected: "revision", isDir: false },
  ])();
  expect(calls().map(([, args]) => args.request)).toEqual([
    { action: "duplicate", relative: "src", expected: "directory" },
  ]);
});

it("retargets clean open tabs on confirmed partial moves, supports undo, and leaves tabs untouched on denied permissions", async () => {
  const history = createFileHistory();
  const open = vi.fn();
  const retarget = vi.fn();
  const foreignRetarget = vi.fn();
  let tabs = {
    files: [
      { relative: "file.txt", pinned: false },
      { relative: "next.txt", pinned: false },
    ],
    closed: [] as { relative: string; pinned: false }[],
    active: "file.txt",
  };
  const foreignOwner = { ...owner, workspaceId: "other-ws", root: "/work/other" };
  const hook = renderHook(
    ({ currentTabs }) => {
      useExplorerMutations(owner, currentTabs, open, 0, history, retarget);
      useExplorerMutations(foreignOwner, tabs, vi.fn(), 0, undefined, foreignRetarget);
    },
    { initialProps: { currentTabs: tabs } },
  );
  const move = prepareExplorerMove(owner, 0, history);

  // Denied permissions: zero retargeting
  local.invoke.mockImplementationOnce(async (id, args) => read(id, args));
  local.invoke.mockImplementation(async (id, args) => {
    if (id === command)
      throw Error("Couldn't change this item. Check its name and folder permissions.");
    return read(id, args);
  });
  await expect(move(entries)("src", "directory")).rejects.toThrow(/permissions/);
  expect(retarget).not.toHaveBeenCalled();
  expect(foreignRetarget).not.toHaveBeenCalled();

  // Partial move (1 of 2 confirmed): retargets ONLY file.txt, never next.txt or foreign checkout
  local.invoke.mockImplementation(async (id, args) =>
    id === command ? { revisions: ["moved-1"], error: "denied" } : read(id, args),
  );
  await expect(move(entries)("src", "directory")).rejects.toThrow(/^1 of 2 moves confirmed/);
  expect(retarget).toHaveBeenCalledTimes(1);
  expect(retarget.mock.calls[0]![0]).toEqual([{ from: "file.txt", to: "src/file.txt" }]);
  expect(foreignRetarget).not.toHaveBeenCalled();

  // Reflect the retargeted tab state as useWorkspaceTabs does in production
  tabs = {
    ...tabs,
    files: [
      { relative: "src/file.txt", pinned: false },
      { relative: "next.txt", pinned: false },
    ],
    active: "src/file.txt",
  };
  hook.rerender({ currentTabs: tabs });

  // Undo of the confirmed move retargets back src/file.txt -> file.txt
  retarget.mockClear();
  local.invoke.mockImplementation(async (id, args) =>
    id === command ? { revisions: ["undone-1"], error: null } : read(id, args),
  );
  expect(await history.undoFileExplorer()).toBe(true);
  expect(retarget).toHaveBeenCalledTimes(1);
  expect(retarget.mock.calls[0]![0]).toEqual([{ from: "src/file.txt", to: "file.txt" }]);

  // Reflect undone tab state before testing dirty-buffer refusal on redo
  tabs = {
    ...tabs,
    files: [
      { relative: "file.txt", pinned: false },
      { relative: "next.txt", pinned: false },
    ],
    active: "file.txt",
  };
  hook.rerender({ currentTabs: tabs });

  // Dirty buffer before redo blocks redo without calling mutate or retarget
  retarget.mockClear();
  act(() => {
    editFile(owner, "file.txt", "old", "unsaved");
  });
  const callsBefore = calls().length;
  await expect(history.redoFileExplorer()).rejects.toThrow(/Save/);
  expect(calls().length).toBe(callsBefore);
  expect(retarget).not.toHaveBeenCalled();
});
