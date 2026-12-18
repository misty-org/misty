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
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { editFile, useWorkspaceDrafts } from "./workspace_drafts";
import { useExplorerMutations } from "./use_explorer_mutations";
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
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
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
const command = "project_workspace_mutate";
const calls = () => local.invoke.mock.calls.filter(([id]) => id === command);
const read = async (id: string, { path }: { path: string }) => {
  if (id === "project_list_dir")
    return path === owner.root
      ? [file, folder, { name: "unverified", isDir: false }]
      : [{ ...file, name: "child.txt" }];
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
const actionMenu = async (row?: string) => {
  const name = row ? "Actions for " + row : "New file or folder";
  fireEvent.keyDown(await screen.findByRole("button", { name }), { key: "Enter" });
};
async function choose(action: string, row?: string) {
  await actionMenu(row);
  fireEvent.click(await screen.findByRole("menuitem", { name: action }));
  return screen.findByRole(action === "Move to Trash" ? "alertdialog" : "dialog");
}
function submit(dialog: HTMLElement, name: string) {
  const form = within(dialog);
  fireEvent.change(form.getByRole("textbox"), { target: { value: name } });
  fireEvent.click(form.getByRole("button", { name: /^(Create|Rename)$/ }));
}
function sent(request: unknown) {
  expect(calls()).toEqual([
    [command, { workspaceRoot: owner.root, account: owner.account, request }],
  ]);
}

it("confirms a new Markdown name and creates it inside the selected folder", async () => {
  renderExplorer();
  const dialog = await choose("New Markdown", "src");
  expect(calls()).toEqual([]);
  expect(within(dialog).getByDisplayValue("Untitled.md")).toBeTruthy();
  submit(dialog, "design");
  await screen.findByText("File contents");
  sent({ action: "createFile", relative: "src/design.md" });
  expect(local.read).toHaveBeenCalledWith("src/design.md");
});

it("filters the local checkout before ranking and opens only a listed Markdown file", async () => {
  local.invoke.mockImplementation(async (id, args) =>
    id === "project_file_index"
      ? [
          { rel: "docs/History.MDX", isDir: false },
          { rel: "../escape.md", isDir: false },
          { rel: "other.md", isDir: true },
          { rel: "guide.txt", isDir: false },
        ]
      : read(id, args),
  );
  renderExplorer();
  const dialog = await choose("Open Markdown");
  const row = await within(dialog).findByText("History.MDX");
  expect(within(dialog).queryByText(/guide.txt|other.md|escape.md/)).toBeNull();
  fireEvent.click(row);
  await screen.findByText("File contents");
  expect(local.read).toHaveBeenCalledWith("docs/History.MDX");
  expect(calls()).toEqual([]);
});

it("creates at the root and opens the new file only after a scoped success", async () => {
  renderExplorer();
  const dialog = await choose("New file");
  expect(calls()).toEqual([]);
  submit(dialog, "hello.txt");
  await screen.findByText("File contents");
  sent({ action: "createFile", relative: "hello.txt" });
  expect(local.read).toHaveBeenCalledWith("hello.txt");
});

it("creates a folder inside a collapsed directory, expands it and refreshes files", async () => {
  renderExplorer();
  const dialog = await choose("New folder", "src");
  expect(within(dialog).getByRole("textbox", { name: "Name in src" })).toBeTruthy();
  submit(dialog, "images");
  await screen.findByRole("button", { name: "Open src/child.txt" });
  sent({ action: "createFolder", relative: "src/images" });
  expect(local.read).not.toHaveBeenCalled();
});

it("creates a sibling for a file row and rejects traversal, .git and multi-part names", async () => {
  renderExplorer();
  fireEvent.click(await screen.findByRole("button", { name: "Expand src" }));
  const dialog = await choose("New file", "child.txt");
  for (const bad of ["../out", "/etc", ".Git", "a/b", "x\\y", "f\u202etxt"]) {
    submit(dialog, bad);
    await within(dialog).findByText(/one file or folder name/);
    expect(calls()).toEqual([]);
  }
  submit(dialog, "new.txt");
  await screen.findByText("File contents");
  sent({ action: "createFile", relative: "src/new.txt" });
});

it("renames the exact revision and retains the name on a rejected collision", async () => {
  renderExplorer();
  const dialog = await choose("Rename", "file.txt");
  expect((within(dialog).getByRole("textbox") as HTMLInputElement).value).toBe("file.txt");
  local.invoke.mockRejectedValueOnce("An item with that name already exists.");
  submit(dialog, "taken");
  await within(dialog).findByText(/already exists/);
  expect((within(dialog).getByRole("textbox") as HTMLInputElement).value).toBe("taken");
  sent({ action: "rename", relative: "file.txt", expected: "revision", name: "taken" });
  local.invoke.mockClear();
  submit(dialog, "next.txt");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  sent({ action: "rename", relative: "file.txt", expected: "revision", name: "next.txt" });
});

it("names the reviewed folder and all its contents and never falls back to delete", async () => {
  renderExplorer();
  const trash = "Move to Trash";
  const first = await choose(trash, "src");
  expect(within(first).getByText(/src.*all its contents/)).toBeTruthy();
  fireEvent.click(within(first).getByRole("button", { name: "Cancel" }));
  expect(calls()).toEqual([]);
  const second = await choose(trash, "src");
  local.invoke.mockClear().mockRejectedValueOnce(new Error("plugin /secret/path"));
  fireEvent.click(within(second).getByRole("button", { name: trash }));
  await within(second).findByText(/check desktop access/);
  sent({ action: "trash", relative: "src", expected: "directory" });
  expect(local.invoke).toHaveBeenCalledOnce();
  expect(screen.queryByText(/secret/)).toBeNull();
});

it("disables rename and Trash on an older host that omitted the item revision", async () => {
  renderExplorer();
  await actionMenu("unverified");
  for (const name of ["Rename", "Move to Trash"]) {
    const item = await screen.findByRole("menuitem", { name });
    expect(item.getAttribute("aria-disabled")).toBe("true");
  }
  expect(calls()).toEqual([]);
});

it("retargets a clean open editor inside a renamed folder and blocks when dirty", async () => {
  local.invoke.mockImplementation(async (id, args) =>
    id === command ? "renamed-src" : read(id, args),
  );
  renderExplorer("src/child.txt");
  await screen.findByText("File contents");
  const dialog = await choose("Rename", "src");
  submit(dialog, "lib");
  await waitFor(() =>
    sent({ action: "rename", relative: "src", expected: "directory", name: "lib" }),
  );
  await waitFor(() => expect(local.read).toHaveBeenCalledWith("lib/child.txt"));
  // Dirty buffer in descendant still blocks rename
  act(() => {
    editFile(owner, "lib/child.txt", "File contents", "edited");
  });
  local.invoke.mockClear();
  const second = await choose("Rename", "src");
  // Even before disk refresh, dirty draft at destination blocks
  submit(second, "lib");
  await within(second).findByText(/close the affected files/);
  expect(calls()).toEqual([]);
});

it("rechecks unsaved edits from other views after opening a confirmation", async () => {
  renderExplorer();
  const dialog = await choose("Move to Trash", "src");
  act(() =>
    editFile(
      { ...owner, root: owner.root + "/src", viewId: "other" },
      "doc.md",
      "original",
      "pending",
    ),
  );
  fireEvent.click(within(dialog).getByRole("button", { name: "Move to Trash" }));
  await within(dialog).findByText(/close the affected files/);
  expect(calls()).toEqual([]);
  expect([...useWorkspaceDrafts.getState().drafts.values()][0].text).toBe("pending");
});

it("refuses a replacement source and a checkout refresh even at the same path", async () => {
  renderExplorer();
  const dialog = await choose("New folder");
  local.source = source();
  submit(dialog, "new");
  await within(dialog).findByText(/workspace changed/);
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  const another = await choose("New file");
  act(() => checkoutChanged(owner.root));
  submit(another, "note.txt");
  await within(another).findByText(/workspace changed/);
  expect(calls()).toEqual([]);
});

const renderActions = (open = vi.fn()) =>
  renderHook(() => useExplorerMutations(owner, { files: [], closed: [] }, open, 0));

it("guards T3 editors, empty revisions and different Space owners on direct dispatch", async () => {
  const { result } = renderActions();
  const target = { action: "trash", relative: "src", expected: "rev", isDir: true } as const;
  await expect(result.current({ ...target, expected: "" })("")).rejects.toThrow(/Refresh/);
  local.dirtyChildren.mockReturnValue(true);
  await expect(result.current(target)("")).rejects.toThrow(/close/);
  expect(local.dirtyChildren).toHaveBeenCalledWith("/work/checkout/src");
  local.dirtyChildren.mockReturnValue(false);
  local.dirty.mockReturnValue(true);
  await expect(result.current(target)("")).rejects.toThrow(/close/);
  local.source = { ...source(), scope: "other" };
  await expect(result.current(target)("")).rejects.toThrow(/workspace changed/);
  expect(local.invoke).not.toHaveBeenCalled();
});

it("does not open a new tab after the scope changes in flight or launch a duplicate request", async () => {
  const open = vi.fn();
  const { result } = renderActions(open);
  let finish!: () => void;
  local.invoke.mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
  );
  const change = result.current({ action: "createFile", parent: "" });
  const saving = change("help.md");
  await expect(change("help.md")).rejects.toThrow(/in progress/);
  local.source = undefined;
  finish();
  expect(await saving).toBe(false);
  expect(open).not.toHaveBeenCalled();
  expect(calls()).toHaveLength(1);
});

it("duplicates a reviewed file without moving the open editor or prompting for a destination", async () => {
  renderExplorer("file.txt");
  await screen.findByText("File contents");
  await actionMenu("file.txt");
  fireEvent.click(await screen.findByRole("menuitem", { name: "Duplicate" }));
  await waitFor(() => sent({ action: "duplicate", relative: "file.txt", expected: "revision" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  await screen.findByText("File contents");
  expect(local.read.mock.calls.every(([path]) => path === "file.txt")).toBe(true);
});

it("offers folder duplication separately and requires a listing revision", async () => {
  renderExplorer();
  await actionMenu("src");
  const menu = await screen.findByRole("menu");
  expect(within(menu).getByRole("menuitem", { name: "Duplicate folder" })).toBeTruthy();
  fireEvent.keyDown(menu, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  await actionMenu("unverified");
  expect(
    (await screen.findByRole("menuitem", { name: "Duplicate" })).getAttribute("aria-disabled"),
  ).toBe("true");
  expect(calls()).toEqual([]);
});

it("keeps undo and redo in the file tree and uses each post-rename revision", async () => {
  local.invoke.mockImplementation(async (id, args) =>
    id === command ? "after-" + calls().length : read(id, args),
  );
  renderExplorer();
  submit(await choose("Rename", "file.txt"), "name.txt");
  await waitFor(() => expect(calls()).toHaveLength(1));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.keyDown(await screen.findByRole("button", { name: "Open file.txt" }), {
    key: "z",
    metaKey: true,
  });
  await waitFor(() => expect(calls()).toHaveLength(2));
  expect(calls()[1]?.[1].request).toEqual({
    action: "rename",
    relative: "name.txt",
    name: "file.txt",
    expected: "after-1",
  });
  fireEvent.keyDown(await screen.findByRole("button", { name: "Open file.txt" }), {
    key: "z",
    metaKey: true,
    shiftKey: true,
  });
  await waitFor(() => expect(calls()).toHaveLength(3));
  expect(calls()[2]?.[1].request).toEqual({
    action: "rename",
    relative: "file.txt",
    name: "name.txt",
    expected: "after-2",
  });
});

it("renames back through a chain, invalidates older history on duplicate, and refuses stale roots", async () => {
  const { createFileHistory } = await import("./file_explorer_undo");
  const history = createFileHistory();
  const { result } = renderHook(() =>
    useExplorerMutations(owner, { files: [], closed: [] }, vi.fn(), 0, history),
  );
  local.invoke.mockImplementation(async () => "token-" + calls().length);
  const rename = (relative: string, name: string, expected: string) =>
    result.current({ action: "rename", relative, expected, isDir: false })(name);
  await rename("a", "b", "original");
  await rename("b", "c", "token-1");
  await history.undoFileExplorer();
  await history.undoFileExplorer();
  expect(calls()[3]?.[1].request).toEqual({
    action: "rename",
    relative: "b",
    name: "a",
    expected: "token-3",
  });
  await history.redoFileExplorer();
  expect(calls()[4]?.[1].request).toEqual({
    action: "rename",
    relative: "a",
    name: "b",
    expected: "token-4",
  });
  await result.current({ action: "duplicate", relative: "b", expected: "token-5", isDir: false })(
    "",
  );
  expect(history.snapshot()).toBe(0);
  await result.current({ action: "createFolder", parent: "" })("next");
  local.source = source();
  await expect(history.undoFileExplorer()).rejects.toThrow(/original workspace/);
  expect(calls()).toHaveLength(7);
});

it("uses empty-only guarded Trash for an undo of creation and no-overwrite creation for redo", async () => {
  const { createFileHistory } = await import("./file_explorer_undo");
  const history = createFileHistory();
  const { result } = renderHook(() =>
    useExplorerMutations(owner, { files: [], closed: [] }, vi.fn(), 0, history),
  );
  local.invoke
    .mockResolvedValueOnce("created")
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce("redone");
  await result.current({ action: "createFolder", parent: "src" })("new");
  await history.undoFileExplorer();
  expect(calls()[1]?.[1].request).toEqual({
    action: "undoCreate",
    relative: "src/new",
    directory: true,
    expected: "created",
  });
  await history.redoFileExplorer();
  expect(calls()[2]?.[1].request).toEqual({ action: "createFolder", relative: "src/new" });
});

it("sends exactly the reviewed folder revision from the destination picker", async () => {
  local.invoke.mockImplementation(async (id, args) =>
    id === command ? { revisions: ["moved"], error: null } : read(id, args),
  );
  renderExplorer();
  const dialog = await choose("Move to folder", "file.txt");
  const picker = within(dialog);
  fireEvent.click(await picker.findByText("src"));
  await picker.findByText("No subfolders");
  expect(calls()).toHaveLength(0);
  fireEvent.click(picker.getByRole("button", { name: "Move here" }));
  await waitFor(() =>
    sent({
      action: "move",
      destination: "src",
      destinationExpected: "directory",
      items: [{ relative: "file.txt", expected: "revision" }],
    }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("reviews a folder copy before submitting its original revision", async () => {
  renderExplorer();
  const dialog = await choose("Duplicate folder", "src");
  expect(calls()).toHaveLength(0);
  fireEvent.click(within(dialog).getByRole("button", { name: "Duplicate folder" }));
  await waitFor(() => sent({ action: "duplicate", relative: "src", expected: "directory" }));
});
