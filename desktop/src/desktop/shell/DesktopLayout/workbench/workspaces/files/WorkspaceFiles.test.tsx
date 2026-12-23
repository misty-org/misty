import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { createEditorMemory } from "./editor_tabs";
import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { act, cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { WorkspaceFiles } from "./WorkspaceFiles";
import { Button } from "@misty/ui";

const local = vi.hoisted(() => ({
  invoke: vi.fn(),
  onClose: vi.fn(),
  onRead: vi.fn(),
  setOpen: vi.fn(),
  setDirty: vi.fn(),
  external: vi.fn(),
  confirm: vi.fn(),
}));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: local.external }));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));
vi.mock("@/features/app-windows", () => ({
  setWorkspaceFileDirty: local.setDirty,
  useWorkspaceViewFocused: () => true,
  useSpaceWindowStore: { subscribe: () => () => {} },
}));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: local.confirm }));
vi.mock("@/features/files", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/shortcuts", () => ({ useShortcutLabel: () => "Cmd+P" }));
vi.mock("@/desktop/shell/DesktopLayout/search/search_store", () => ({
  useSearchDialog: { getState: () => ({ setOpen: local.setOpen }) },
}));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => false,
  isHtmlFile: (path: string) => path.endsWith(".html"),
  isMarkdownFile: (path: string) => path.endsWith(".md"),
  WorkspaceSourcePreview: ({
    binding,
  }: {
    binding: {
      text: string;
      beginReview?(): unknown;
      error?: string;
      markdown?: { shown: boolean; render(text: string): React.ReactNode };
      line?: number;
      column?: number;
      onSearchWorkspace(query: string): void;
      onSave(): Promise<void>;
      onChange(text: string): void;
    };
  }) => (
    <>
      {binding.markdown?.shown ? (
        binding.markdown.render(binding.text)
      ) : (
        <span>{[binding.text, binding.line, binding.column].filter(Boolean).join(" ")}</span>
      )}
      {binding.error && <span>{binding.error}</span>}
      {binding.beginReview && <Button onClick={() => binding.beginReview?.()}>Review line</Button>}
      <Button onClick={() => binding.onSearchWorkspace("needle")}>Find selection</Button>
      <Button onClick={() => binding.onChange("Edited text")}>Edit</Button>
      <Button onClick={() => void binding.onSave()}>Save</Button>
    </>
  ),
}));

const props = {
  scope: "owner",
  workspaceId: "workspace",
  viewId: "view",
  name: "Preview",
  account: "alice",
  root: "/trees/branch",
  onRead: local.onRead,
  onClose: local.onClose,
};
const btn = (name: string) => screen.getByRole("button", { name });
const file = (text: string) => ({ kind: "text", text, truncated: false, size: 42 });
const listing = (path: string) =>
  path.endsWith("/src")
    ? [{ name: "demo.ts", isDir: false }]
    : [
        { name: "src", isDir: true },
        { name: "README.md", isDir: false },
      ];

beforeEach(() => {
  vi.resetAllMocks();
  local.invoke.mockImplementation(async (command: string, { path }: { path: string }) => {
    if (command === "project_list_dir") return listing(path);
    if (command === "project_workspace_dirty" || command === "project_write_file") return;
    if (command === "project_read_file")
      return file(path.endsWith(".ts") ? "worktree code" : "Read me");
    throw new Error("Unexpected action");
  });
});
afterEach(cleanup);

it("preserves edits through tab changes and only saves on request to the authorized checkout", async () => {
  render(<WorkspaceFiles {...props} target={{ relative: "src/demo.ts" }} />);
  await screen.findByText("worktree code");
  fireEvent.click(btn("Edit"));
  expect(local.setDirty).toHaveBeenLastCalledWith(expect.any(String), "view", true);
  fireEvent.click(btn("Open README.md"));
  await screen.findByText("Read me");
  fireEvent.click(btn("Back to workspace"));
  expect(local.onClose).not.toHaveBeenCalled();
  await screen.findByText("Edited text");
  local.confirm.mockResolvedValueOnce(false);
  fireEvent.click(btn("Close src/demo.ts"));
  await waitFor(() => expect(local.confirm).toHaveBeenCalledOnce());
  expect(local.invoke).not.toHaveBeenCalledWith("project_write_file", expect.anything());
  fireEvent.click(btn("Save"));
  await waitFor(() =>
    expect(local.setDirty).toHaveBeenLastCalledWith(expect.any(String), "view", false),
  );
  expect(local.invoke).toHaveBeenCalledWith("project_write_file", {
    path: "/trees/branch/src/demo.ts",
    workspaceRoot: props.root,
    account: props.account,
    expected: "worktree code",
    content: "Edited text",
  });
  await screen.findByText("Edited text");
  fireEvent.click(btn("Back to workspace"));
  expect(local.onClose).toHaveBeenCalledOnce();
});

it("browses only the selected worktree, keeps two tabs and supports Quick Open positions", async () => {
  const { rerender } = render(<WorkspaceFiles {...props} />);
  await screen.findByRole("button", { name: "Expand src" });
  expect(local.invoke).toHaveBeenCalledTimes(1);
  fireEvent.click(btn("Expand src"));
  fireEvent.click(await screen.findByRole("button", { name: "Open src/demo.ts" }));
  await screen.findByText("worktree code");
  fireEvent.click(btn("Open README.md"));
  await screen.findByText("Read me");
  fireEvent.click(btn("Quick Open files"));
  expect(local.setOpen).toHaveBeenCalledExactlyOnceWith(true, "~");
  rerender(<WorkspaceFiles {...props} target={{ relative: "src/demo.ts", line: 22, column: 8 }} />);
  await screen.findByText("worktree code 22 8");
  expect(screen.getAllByRole("tab").length).toBe(2);
  for (const [command, args] of local.invoke.mock.calls) {
    expect(["project_list_dir", "project_read_file"]).toContain(command);
    expect(args.account).toBe("alice");
    expect(args.workspaceRoot).toBe("/trees/branch");
    expect(args.path).toMatch(/^\/trees\/branch(?:\/|$)/);
  }
  fireEvent.click(btn("Back to workspace"));
  expect(local.onClose).toHaveBeenCalledOnce();
});

it("does not publish a stale read after another file is selected", async () => {
  let finish!: (value: ReturnType<typeof file>) => void;
  local.invoke.mockImplementation(async (command: string, { path }: { path: string }) => {
    if (command === "project_list_dir") return listing(path);
    if (path.endsWith(".ts"))
      return new Promise((resolve) => {
        finish = resolve;
      });
    return file("Read me");
  });
  render(<WorkspaceFiles {...props} target={{ relative: "src/demo.ts" }} />);
  await waitFor(() => expect(finish).toBeTypeOf("function"));
  fireEvent.click(btn("Open README.md"));
  await screen.findByText("Read me");
  await act(async () => {
    finish(file("Obsolete"));
  });
  expect(screen.queryByText("Obsolete")).toBeNull();
  expect(local.onRead).toHaveBeenCalledExactlyOnceWith("README.md");
});

it("ports the combined search strip with explicit text scans, file-name previews and editor positions", async () => {
  local.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === "project_list_dir") return listing(String(args.path));
    if (command === "project_file_index") return [{ rel: "src/demo.ts", isDir: false }];
    if (command === "project_search_text")
      return [
        { path: "src/demo.ts", text: "const demo = 1", line: 7, column: 8, highlight: [6, 10] },
      ];
    if (command === "project_read_file") return file("code");
    throw new Error("Unexpected call");
  });
  render(<WorkspaceFiles {...props} />);
  fireEvent.click(btn("Search files"));
  const query = screen.getByRole("combobox", { name: "Search workspace files" });
  fireEvent.change(query, { target: { value: "demo" } });
  await screen.findByRole("option", { name: "Open src/demo.ts" });
  expect(local.invoke).not.toHaveBeenCalledWith("project_search_text", expect.anything());
  fireEvent.click(btn("Match whole word"));
  fireEvent.click(btn("Text search filters"));
  fireEvent.change(screen.getByLabelText("Files to include"), { target: { value: "*.ts" } });
  fireEvent.click(screen.getByRole("option", { name: "Search text" }));
  const hit = await screen.findByRole("option", { name: "Open src/demo.ts:7" });
  expect(local.invoke).toHaveBeenCalledWith("project_search_text", {
    account: props.account,
    path: props.root,
    workspaceRoot: props.root,
    query: "demo",
    workspaceOptions: {
      caseSensitive: false,
      wholeWord: true,
      regex: false,
      include: "*.ts",
      exclude: "",
    },
  });
  fireEvent.click(hit);
  await screen.findByText("code 7 8");
  fireEvent.click(btn("Close file search"));
  expect(screen.queryByRole("combobox", { name: "Search workspace files" })).toBeNull();
  expect(document.activeElement).toBe(btn("Search files"));
});

async function chooseFileAction(name: string) {
  fireEvent.keyDown(btn("More file actions"), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name }));
}

it("pins an editor, preserves dirty tabs during bulk close and restores the last selection", async () => {
  const { rerender } = render(
    <WorkspaceFiles {...props} target={{ relative: "src/demo.ts", line: 4 }} />,
  );
  await screen.findByText("worktree code 4");
  await chooseFileAction("Pin tab");
  expect(screen.queryByRole("button", { name: "Close src/demo.ts" })).toBeNull();
  fireEvent.click(btn("Open README.md"));
  await screen.findByText("Read me");
  fireEvent.click(btn("Edit"));
  rerender(
    <WorkspaceFiles {...props} target={{ relative: "src/other.ts", line: 17, column: 2 }} />,
  );
  await screen.findByText("worktree code 17 2");
  await chooseFileAction("Close all editor tabs");
  await screen.findByText("Edited text");
  expect(screen.getAllByRole("tab")).toHaveLength(2);
  expect(local.confirm).not.toHaveBeenCalled();
  expect(local.invoke).not.toHaveBeenCalledWith("project_write_file", expect.anything());
  await chooseFileAction("Save all files");
  await waitFor(() =>
    expect(local.invoke).toHaveBeenCalledWith(
      "project_write_file",
      expect.objectContaining({ path: props.root + "/README.md" }),
    ),
  );
  await chooseFileAction("Reopen closed file");
  await screen.findByText("worktree code 17 2");
  expect(screen.getAllByRole("tab")).toHaveLength(3);
});

it("only closes the requested file after a delayed discard and keeps the new active tab", async () => {
  let confirm!: (answer: boolean) => void;
  local.confirm.mockImplementation(
    () =>
      new Promise((resolve) => {
        confirm = resolve;
      }),
  );
  render(<WorkspaceFiles {...props} target={{ relative: "src/demo.ts" }} />);
  await screen.findByText("worktree code");
  fireEvent.click(btn("Edit"));
  fireEvent.click(btn("Close src/demo.ts"));
  fireEvent.click(btn("Open README.md"));
  await screen.findByText("Read me");
  await act(async () => confirm(true));
  expect(screen.getAllByRole("tab")).toHaveLength(1);
  expect(screen.getByText("Read me")).toBeTruthy();
  await chooseFileAction("Close all editor tabs");
  expect(screen.queryByRole("tab")).toBeNull();
  fireEvent.click(btn("Reopen closed file"));
  await screen.findByText("Read me");
});

it("previews Markdown without loading images and opens linked source on this checkout only", async () => {
  const source = [
    "# Overview",
    "[Demo](./src/demo.ts#L4C2) [Outside](../secret) [Site](https://example.test/)",
    "![Remote](https://example.test/pixel) ![Local](pic.png)",
    "<img src='/not-allowed.png' />",
  ].join("\n\n");
  local.invoke.mockImplementation(async (cmd: string, { path }: { path: string }) => {
    if (cmd === "project_list_dir") return listing(path);
    if (cmd === "project_read_file") return file(path.endsWith(".md") ? source : "next");
    throw new Error("Unexpected call");
  });
  render(<WorkspaceFiles {...props} target={{ relative: "README.md" }} />);
  await screen.findByRole("button", { name: "Edit" });
  await chooseFileAction("Open Markdown preview");
  await screen.findByRole("heading", { name: "Overview" });
  expect(screen.queryByRole("img")).toBeNull();
  expect(screen.queryByRole("button", { name: "Outside" })).toBeNull();
  expect(local.external).not.toHaveBeenCalled();
  expect(local.invoke).toHaveBeenCalledTimes(2);
  fireEvent.click(btn("Demo"));
  await screen.findByText("next 4 2");
  expect(
    local.invoke.mock.calls.filter(([op]) => op === "project_read_file").map(([, args]) => args),
  ).toEqual(
    ["README.md", "src/demo.ts"].map((relative) => ({
      account: props.account,
      workspaceRoot: props.root,
      path: props.root + "/" + relative,
    })),
  );
});

it("restores pinned tabs and positions on returning to this view, never to another checkout", async () => {
  const memory = createEditorMemory();
  const first = render(
    <WorkspaceFiles {...props} memory={memory} target={{ relative: "src/demo.ts", line: 8 }} />,
  );
  await screen.findByText("worktree code 8");
  await chooseFileAction("Pin tab");
  first.rerender(
    <WorkspaceFiles
      {...props}
      memory={memory}
      target={{ relative: "spec/demo.ts", line: 14, column: 2 }}
    />,
  );
  await screen.findByText("worktree code 14 2");
  fireEvent.click(btn("Back to workspace"));
  first.unmount();
  local.invoke.mockClear();
  const back = render(<WorkspaceFiles {...props} memory={memory} />);
  await screen.findByText("worktree code 14 2");
  expect(screen.getAllByRole("tab").map((tab) => tab.textContent)).toEqual([
    "src/demo.ts",
    "spec/demo.ts",
  ]);
  expect(screen.queryByRole("button", { name: "Close src/demo.ts" })).toBeNull();
  expect(
    local.invoke.mock.calls
      .filter(([op]) => op === "project_read_file")
      .map(([, args]) => args.path),
  ).toEqual(["/trees/branch/spec/demo.ts"]);
  back.unmount();
  local.invoke.mockClear();
  render(<WorkspaceFiles {...props} memory={memory} root="/trees/other" />);
  await screen.findByRole("button", { name: "Expand src" });
  expect(screen.queryByRole("tab")).toBeNull();
  expect(local.invoke).not.toHaveBeenCalledWith("project_read_file", expect.anything());
});

it("reloads only the changed checkout and preserves a draft against its original base", async () => {
  let disk = "first";
  local.invoke.mockImplementation(async (op: string, { path }: { path: string }) => {
    if (op === "project_read_file") return file(disk);
    if (op === "project_list_dir") return listing(path);
    if (op === "project_workspace_dirty") return;
    throw new Error("Unexpected write");
  });
  render(<WorkspaceFiles {...props} target={{ relative: "README.md" }} />);
  await screen.findByText("first");
  disk = "second";
  act(() => checkoutChanged("/other"));
  expect(local.onRead).toHaveBeenCalledTimes(1);
  act(() => checkoutChanged(props.root));
  await screen.findByText("second");
  fireEvent.click(btn("Edit"));
  disk = "third";
  act(() => checkoutChanged(props.root));
  await screen.findByText(/This file changed on disk/);
  expect(screen.getByText("Edited text")).toBeTruthy();
  local.confirm.mockResolvedValue(true);
  fireEvent.click(btn("Discard file changes"));
  await screen.findByText("third");
  expect(local.invoke).not.toHaveBeenCalledWith("project_write_file", expect.anything());
});

it("indexes recent files on demand, suppresses stale paths and jumps to file:line:column", async () => {
  Element.prototype.scrollIntoView ??= () => undefined;
  const history = { recent: () => ["src/demo.ts", "missing.ts"], clearRecent: vi.fn() };
  const read = local.invoke.getMockImplementation()!;
  local.invoke.mockImplementation(async (command: string, args: unknown) =>
    command === "project_file_index"
      ? [
          { rel: "src/demo.ts", isDir: false },
          { rel: "not-recent.ts", isDir: false },
        ]
      : read(command, args),
  );
  render(<WorkspaceFiles {...props} history={history} />);
  expect(local.invoke).not.toHaveBeenCalledWith("project_file_index", expect.anything());
  fireEvent.click(btn("Recent files"));
  await screen.findByText("demo.ts");
  expect(screen.queryByText("missing.ts")).toBeNull();
  expect(screen.queryByText("not-recent.ts")).toBeNull();
  expect(local.invoke).not.toHaveBeenCalledWith("project_read_file", expect.anything());
  fireEvent.change(screen.getByLabelText("Search recent files"), {
    target: { value: "demo:11:2" },
  });
  fireEvent.click(await screen.findByText("demo.ts"));
  await screen.findByText("worktree code 11 2");
  fireEvent.click(btn("Recent files"));
  fireEvent.click(btn("Clear recent files"));
  expect(history.clearRecent).toHaveBeenCalledOnce();
  expect(screen.getByText("worktree code 11 2")).toBeTruthy();
});

it("navigates between exact file positions without saving or dropping edits", async () => {
  const first = { relative: "src/demo.ts", line: 8, column: 7 };
  const other = { relative: "README.md", line: 2, column: 4 };
  const pane = render(<WorkspaceFiles {...props} target={first} />);
  await screen.findByText("worktree code 8 7");
  fireEvent.click(btn("Edit"));
  await screen.findByText("Edited text 8 7");
  pane.rerender(<WorkspaceFiles {...props} target={other} />);
  await screen.findByText("Read me 2 4");
  fireEvent.click(btn("Previous editor location"));
  await screen.findByText("Edited text 8 7");
  fireEvent.click(btn("Next editor location"));
  await screen.findByText("Read me 2 4");
  expect(local.invoke).not.toHaveBeenCalledWith("project_write_file", expect.anything());
  fireEvent.click(btn("Previous editor location"));
  await screen.findByText("Edited text 8 7");
  fireEvent.click(btn("Save"));
  await waitFor(() =>
    expect(local.setDirty).toHaveBeenLastCalledWith(expect.any(String), "view", false),
  );
});

it("resumes cursor history only within the same view and checkout", async () => {
  const memory = createEditorMemory();
  const first = { relative: "src/demo.ts", line: 31, column: 7 };
  const pane = render(<WorkspaceFiles {...props} memory={memory} target={first} />);
  await screen.findByText("worktree code 31 7");
  fireEvent.click(btn("Open README.md"));
  await screen.findByText("Read me");
  pane.unmount();
  const back = render(<WorkspaceFiles {...props} memory={memory} />);
  await screen.findByText("Read me");
  fireEvent.click(btn("Previous editor location"));
  await screen.findByText("worktree code 31 7");
  back.unmount();
  local.invoke.mockClear();
  render(<WorkspaceFiles {...props} memory={memory} root="/trees/other" />);
  expect(btn("Previous editor location").hasAttribute("disabled")).toBe(true);
  expect(btn("Next editor location").hasAttribute("disabled")).toBe(true);
  expect(local.invoke).not.toHaveBeenCalledWith("project_read_file", expect.anything());
});

it("seeds explorer text search from a selection and opens the scoped hit even if the file index finishes later", async () => {
  let finish!: (rows: { rel: string; isDir: boolean }[]) => void;
  const pending = new Promise<{ rel: string; isDir: boolean }[]>((resolve) => {
    finish = resolve;
  });
  local.invoke.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === "project_list_dir") return listing(String(args.path));
    if (command === "project_read_file") return file("code");
    if (command === "project_file_index") return pending;
    if (command === "project_search_text")
      return [{ path: "src/demo.ts", line: 8, column: 12, text: "needle" }];
    throw new Error("Unexpected call");
  });
  render(<WorkspaceFiles {...props} target={{ relative: "src/demo.ts" }} />);
  fireEvent.click(await screen.findByRole("button", { name: "Find selection" }));
  await screen.findByRole("option", { name: "Open src/demo.ts:8" });
  expect(local.invoke).toHaveBeenCalledWith(
    "project_search_text",
    expect.objectContaining({
      account: "alice",
      workspaceRoot: props.root,
      query: "needle",
      workspaceOptions: expect.objectContaining({ regex: false }),
    }),
  );
  await act(async () => {
    finish([{ rel: "src/needle.ts", isDir: false }]);
    await pending;
  });
  await screen.findByRole("option", { name: "Open src/needle.ts" });
  const field = screen.getByRole("combobox", { name: "Search workspace files" });
  fireEvent.keyDown(field, { key: "Enter" });
  await screen.findByText("code 8 12");
  fireEvent.click(btn("Close file search"));
  fireEvent.click(btn("Search files"));
  expect(
    screen.getByRole("combobox", { name: "Search workspace files" }).getAttribute("value"),
  ).toBe("");
  expect(local.invoke.mock.calls.filter(([id]) => id === "project_search_text")).toHaveLength(1);
});

it("binds review to the active file and editor text without saving the file", async () => {
  const review = vi.fn();
  render(<WorkspaceFiles {...props} review={review} target={{ relative: "src/demo.ts" }} />);
  fireEvent.click(await screen.findByText("Edit"));
  fireEvent.click(btn("Review line"));
  expect(review).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ scope: "owner", viewId: "view", root: props.root, account: "alice" }),
    "src/demo.ts",
    "worktree code",
    undefined,
    "Edited text",
  );
  expect(local.invoke).not.toHaveBeenCalledWith("project_write_file", expect.anything());
  local.confirm.mockResolvedValue(true);
  fireEvent.click(btn("Discard file changes"));
  await screen.findByText("worktree code");
});
