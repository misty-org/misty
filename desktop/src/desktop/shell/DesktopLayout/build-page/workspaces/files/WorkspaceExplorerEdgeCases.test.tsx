import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beginEditorPathMove } from "./editor_path_move";
import { prepareExplorerMove } from "./file_explorer_move";
import { createFileHistory } from "./file_explorer_undo";
import { editors } from "./file_explorer_writes";
import { editFile, useWorkspaceDrafts } from "./workspace_drafts";
import { WorkspaceFiles } from "./WorkspaceFiles";

const local = vi.hoisted(() => ({
  invoke: vi.fn(),
  read: vi.fn(),
  dirty: vi.fn(),
  dirtyChildren: vi.fn(),
  source: undefined as unknown,
  confirm: vi.fn(),
}));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: local.confirm }));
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
const command = "project_workspace_mutate";
const calls = () => local.invoke.mock.calls.filter(([id]) => id === command);

const baseRoot = [
  { name: "file.txt", isDir: false, mutationRevision: "rev-file" },
  { name: "other.txt", isDir: false, mutationRevision: "rev-other" },
  { name: "src", isDir: true, mutationRevision: "rev-src" },
  { name: "dest", isDir: true, mutationRevision: "rev-dest" },
];
const baseSrc = [{ name: "child.txt", isDir: false, mutationRevision: "rev-child" }];

let rootEntries = baseRoot;
let srcEntries = baseSrc;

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

async function choose(action: string, row?: string) {
  const name = row ? "Actions for " + row : "New file or folder";
  fireEvent.keyDown(await screen.findByRole("button", { name }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: action }));
  return screen.findByRole(action === "Move to Trash" ? "alertdialog" : "dialog");
}

function submit(dialog: HTMLElement, name: string) {
  const form = within(dialog);
  fireEvent.change(form.getByRole("textbox"), { target: { value: name } });
  fireEvent.click(form.getByRole("button", { name: /^(Create|Rename)$/ }));
}

beforeEach(() => {
  vi.resetAllMocks();
  sessionStorage.clear();
  rootEntries = [...baseRoot];
  srcEntries = [...baseSrc];
  local.source = { ...owner, id: owner.workspaceId };
  local.dirty.mockReturnValue(false);
  local.dirtyChildren.mockReturnValue(false);
  local.confirm.mockResolvedValue(true);
  local.invoke.mockImplementation(async (id: string, args: { path?: string }) => {
    if (id === "project_list_dir") {
      if (args.path === owner.root) return rootEntries;
      if (args.path === owner.root + "/src") return srcEntries;
      return [];
    }
    if (id === "project_read_file")
      return { kind: "text", text: "File contents", truncated: false, size: 13 };
    if (id === command) return "next-rev";
    throw Error("Unexpected call: " + id);
  });
});

afterEach(() => {
  cleanup();
  useWorkspaceDrafts.setState({ drafts: new Map() });
});

it("allows case-only rename of a clean open tab and retargets undo/redo cleanly", async () => {
  renderExplorer("file.txt");
  await screen.findByText("File contents");

  const dialog = await choose("Rename", "file.txt");
  submit(dialog, "File.txt");
  await waitFor(() => expect(local.read).toHaveBeenCalledWith("File.txt"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

  // Undo retargets back to file.txt; redo retargets to File.txt
  await waitFor(() => expect(calls()).toHaveLength(1));
  local.read.mockClear();
  fireEvent.keyDown(await screen.findByRole("button", { name: "Open other.txt" }), {
    key: "z",
    metaKey: true,
  });
  await waitFor(() => {
    expect(calls()).toHaveLength(2);
    expect(local.read).toHaveBeenCalledWith("file.txt");
  });
  await act(async () => {
    await Promise.resolve();
  });

  local.read.mockClear();
  fireEvent.keyDown(await screen.findByRole("button", { name: "Open other.txt" }), {
    key: "z",
    metaKey: true,
    shiftKey: true,
  });
  await waitFor(() => {
    expect(calls()).toHaveLength(3);
    expect(local.read).toHaveBeenCalledWith("File.txt");
  });
});

it("ignores in-flight editFile while a path move is active", () => {
  const release = beginEditorPathMove(["/work/checkout/file.txt", "/work/checkout/moved.txt"]);
  try {
    editFile(owner, "file.txt", "before", "after");
    expect(useWorkspaceDrafts.getState().drafts.size).toBe(0);
  } finally {
    release();
  }
  editFile(owner, "file.txt", "before", "after");
  expect(useWorkspaceDrafts.getState().drafts.size).toBe(1);
});

it("allows immediate Undo after createFile and closes the clean auto-opened tab", async () => {
  renderExplorer();
  const dialog = await choose("New file");
  submit(dialog, "fresh.txt");
  await screen.findByRole("tab", { name: "fresh.txt" });

  const treeTarget = await screen.findByRole("button", { name: "Open other.txt" });
  fireEvent.keyDown(treeTarget, { key: "z", metaKey: true });
  await waitFor(() => {
    expect(calls()).toHaveLength(2);
    expect(calls()[1]![1]).toMatchObject({
      request: {
        action: "undoCreate",
        relative: "fresh.txt",
        expected: "next-rev",
        directory: false,
      },
    });
    expect(screen.queryByRole("tab", { name: "fresh.txt" })).toBeNull();
  });
});

it("blocks rename on dirty source, dirty source descendant, clean open destination tab, and stale grant", async () => {
  // 1. Dirty source file blocks rename and preserves draft text
  renderExplorer("file.txt");
  await screen.findByRole("tab", { name: "file.txt" });
  act(() => editFile(owner, "file.txt", "File contents", "Unsaved edit"));
  let dialog = await choose("Rename", "file.txt");
  submit(dialog, "renamed.txt");
  await screen.findByText(/Save your edits and close/i);
  expect(calls()).toHaveLength(0);
  expect([...useWorkspaceDrafts.getState().drafts.values()][0]?.text).toBe("Unsaved edit");

  // 2. Dirty source descendant blocks folder rename
  cleanup();
  useWorkspaceDrafts.setState({ drafts: new Map() });
  renderExplorer("src/child.txt");
  await screen.findByText("File contents");
  act(() => editFile(owner, "src/child.txt", "File contents", "Child edit"));
  dialog = await choose("Rename", "src");
  submit(dialog, "lib");
  await screen.findByText(/Save your edits and close/i);
  expect(calls()).toHaveLength(0);

  // 3. Clean open tab at destination blocks rename (no silent overwrite)
  cleanup();
  useWorkspaceDrafts.setState({ drafts: new Map() });
  renderExplorer("other.txt");
  await screen.findByRole("tab", { name: "other.txt" });
  dialog = await choose("Rename", "file.txt");
  submit(dialog, "other.txt");
  await screen.findByText(/Save your edits and close/i);
  expect(calls()).toHaveLength(0);

  // 4. Stale grant rejection surfaces safe message and keeps tab untouched
  cleanup();
  local.invoke.mockImplementation(async (id: string, args: { path?: string }) => {
    if (id === "project_list_dir") return args.path === owner.root ? rootEntries : srcEntries;
    if (id === "project_read_file")
      return { kind: "text", text: "File contents", truncated: false, size: 13 };
    if (id === command) throw Error("That workspace is no longer linked to this window.");
    throw Error("Unexpected call: " + id);
  });
  renderExplorer("file.txt");
  await screen.findByText("File contents");
  local.read.mockClear();
  dialog = await choose("Rename", "file.txt");
  submit(dialog, "moved.txt");
  await screen.findByText("That workspace is no longer linked to this window.");
  expect(local.read).not.toHaveBeenCalledWith("moved.txt");
});

it("keeps restoreTrash Undo retryable on AlreadyExists refusal", async () => {
  let restoreCalls = 0;
  local.invoke.mockImplementation(
    async (id: string, args: { path?: string; request?: { action: string } }) => {
      if (id === "project_list_dir") return args.path === owner.root ? rootEntries : srcEntries;
      if (id === "project_read_file")
        return { kind: "text", text: "File contents", truncated: false, size: 13 };
      if (id === command) {
        if (args.request?.action === "trash") return "receipt-1";
        if (args.request?.action === "restoreTrash") {
          restoreCalls += 1;
          if (restoreCalls === 1) throw Error("An item with that name already exists.");
          return "rev-restored";
        }
      }
      return "next-rev";
    },
  );
  renderExplorer();
  const dialog = await choose("Move to Trash", "file.txt");
  fireEvent.click(within(dialog).getByRole("button", { name: "Move to Trash" }));
  await waitFor(() => expect(calls()).toHaveLength(1));

  // First Undo hits AlreadyExists -> entry must stay on Undo stack
  const treeTarget = await screen.findByRole("button", { name: "Open other.txt" });
  fireEvent.keyDown(treeTarget, { key: "z", metaKey: true });
  await waitFor(() => expect(restoreCalls).toBe(1));

  // Second Undo retries restoreTrash cleanly
  fireEvent.keyDown(treeTarget, { key: "z", metaKey: true });
  await waitFor(() => expect(restoreCalls).toBe(2));
});

it("retargets confirmed folder descendant on partial bulk move and leaves failed item untouched", async () => {
  local.invoke.mockImplementation(
    async (id: string, args: { path?: string; request?: { action: string } }) => {
      if (id === "project_list_dir") return args.path === owner.root ? rootEntries : srcEntries;
      if (id === "project_read_file")
        return { kind: "text", text: "File contents", truncated: false, size: 13 };
      if (id === command && args.request?.action === "move") {
        return { revisions: ["rev-src-moved"], error: "An item with that name already exists." };
      }
      return "next-rev";
    },
  );
  renderExplorer("src/child.txt");
  await screen.findByText("File contents");

  const registeredOwner = [...editors.keys()][0]!;
  const history = createFileHistory();
  const move = prepareExplorerMove(
    registeredOwner,
    0,
    history,
  )([
    { relative: "src", isDir: true, expected: "rev-src" },
    { relative: "src/child.txt", isDir: false, expected: "rev-child" },
    { relative: "other.txt", isDir: false, expected: "rev-other" },
  ]);
  await expect(move("dest", "rev-dest")).rejects.toThrow("An item with that name already exists.");

  expect(calls()).toHaveLength(1);
  expect(calls()[0]![1]).toMatchObject({
    request: {
      action: "move",
      items: [
        { relative: "src", expected: "rev-src" },
        { relative: "other.txt", expected: "rev-other" },
      ],
      destination: "dest",
    },
  });
  await waitFor(() => expect(local.read).toHaveBeenCalledWith("dest/src/child.txt"));
});
