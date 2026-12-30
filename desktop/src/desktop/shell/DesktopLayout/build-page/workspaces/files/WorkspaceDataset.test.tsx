import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { canPageDataset, readDatasetRange } from "./workspace_files";
import { WorkspaceFiles } from "./WorkspaceFiles";
import { useWorkspaceDrafts, discardFile, saveAllFiles, documentKey } from "./workspace_drafts";

const local = vi.hoisted(() => ({
  invoke: vi.fn(),
  open: vi.fn(),
  dirty: vi.fn(),
  review: vi.fn(),
  chatDirty: false,
}));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: local.open }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: async () => {
    throw Error("Offline");
  },
}));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));
vi.mock("@/features/app-windows", () => ({
  setWorkspaceFileDirty: local.dirty,
  useWorkspaceViewFocused: () => true,
  useSpaceWindowStore: { subscribe: () => () => {} },
}));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/shortcuts", () => ({ useShortcutLabel: () => "Cmd+P" }));
vi.mock("@/desktop/shell/DesktopLayout/search/search_store", () => ({
  useSearchDialog: { getState: () => ({ setOpen: vi.fn() }) },
}));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => local.chatDirty,
  isHtmlFile: (path: string) => path.endsWith(".html"),
  isMarkdownFile: () => false,
  WorkspaceSourcePreview: ({
    binding,
  }: {
    binding: { text: string; beginReview?(): unknown; line?: number };
  }) => (
    <output onClick={() => binding.beginReview?.()} data-line={binding.line}>
      {binding.text}
    </output>
  ),
}));
const owner = {
  scope: "person",
  workspaceId: "work",
  viewId: "view",
  name: "Tree",
  root: "/approved",
  account: "alice",
};
const path = "numbers.csv";
const props = {
  ...owner,
  review: local.review,
  target: { relative: path },
  onClose: vi.fn(),
  onRead: vi.fn(),
};
const initial = '\ufeffA;B\r\n"01";"a\r\nb"\n2;"c"';
let disk = initial;
const draft = () => useWorkspaceDrafts.getState().drafts.get(documentKey(owner, path));
const writes = () => local.invoke.mock.calls.filter(([op]) => op === "project_write_file");
const edit = async () => {
  const grid = await screen.findByRole("grid", { name: "CSV editor" });
  fireEvent.doubleClick(grid.querySelector('[data-csv-row="1"][data-csv-column="0"]')!);
  const input = await screen.findByLabelText("Edit row 2, column 1");
  fireEvent.change(input, { target: { value: '02;"ok"' } });
  return input;
};
const edited = initial.replace('"01"', '"02;""ok"""');
beforeEach(() => {
  vi.resetAllMocks();
  local.chatDirty = false;
  disk = initial;
  local.invoke.mockImplementation(async (op, args) => {
    if (op === "project_list_dir") return [{ name: path, isDir: false }];
    if (op === "project_read_file")
      return { kind: "text", text: disk, truncated: false, size: disk.length };
    if (op === "project_write_file") {
      if (args.expected !== disk) throw Error("Changed on disk");
      disk = args.content;
      return;
    }
    throw Error("Unexpected operation");
  });
});
afterEach(() => {
  cleanup();
  if (draft()) discardFile(owner, path);
});

it("protects in-progress edits, switches to source with Review intact, and saves the exact serialized checkout bytes", async () => {
  render(<WorkspaceFiles {...props} />);
  const input = await edit();
  expect(local.dirty).toHaveBeenCalledWith(expect.any(String), "view", true);
  expect(draft()?.serialized).toBe(edited);
  expect(writes()).toEqual([]);
  fireEvent.keyDown(input, { key: "Enter" });
  fireEvent.click(screen.getByRole("radio", { name: "Source" }));
  const source = await screen.findByRole("status");
  expect(source.textContent).toBe(edited.replace(/\r\n/g, "\n"));
  fireEvent.click(source);
  expect(local.review).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ root: owner.root, account: "alice" }),
    path,
    initial,
    undefined,
    source.textContent,
  );
  fireEvent.click(screen.getByRole("radio", { name: "Table" }));
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(draft()).toBeUndefined());
  expect(writes()).toEqual([
    [
      "project_write_file",
      {
        account: "alice",
        workspaceRoot: owner.root,
        path: "/approved/numbers.csv",
        expected: initial,
        content: edited,
      },
    ],
  ]);
  expect(local.dirty).toHaveBeenLastCalledWith(expect.any(String), "view", false);
});

it("transfers pending edits across remounts and holds external conflicts out of Save all", async () => {
  const pane = render(<WorkspaceFiles {...props} />);
  await edit();
  pane.unmount();
  disk = initial + "\r\n3;other";
  render(<WorkspaceFiles {...props} />);
  await screen.findByText(/This file changed on disk/);
  expect(await saveAllFiles(owner)).toEqual([path]);
  expect(writes()).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: "Keep my edits" }));
  await waitFor(() => expect(draft()?.original).toBe(disk));
  expect(draft()?.serialized).toBe(edited);
  expect(writes()).toEqual([]);
  local.chatDirty = true;
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await screen.findByText(/chat editor/);
  expect(writes()).toEqual([]);
});

it("opens direct line targets in Source and blocks stale content at the save boundary", async () => {
  render(<WorkspaceFiles {...props} target={{ relative: path, line: 3 }} />);
  expect((await screen.findByRole("status")).getAttribute("data-line")).toBe("3");
  fireEvent.click(screen.getByRole("radio", { name: "Table" }));
  const input = await edit();
  disk = initial + "\n3;new";
  fireEvent.keyDown(input, { key: "s", ctrlKey: true });
  await screen.findByText(/This file changed on disk/);
  expect(writes()).toHaveLength(1);
  expect(disk).toBe(initial + "\n3;new");
  expect(draft()?.serialized).toBe(edited);
});

it("keeps live inspection settings across file switches without carrying them into another view", async () => {
  const pane = render(<WorkspaceFiles {...props} />);
  const filter = await screen.findByLabelText<HTMLInputElement>("Filter rows");
  fireEvent.change(filter, { target: { value: "01" } });
  pane.rerender(<WorkspaceFiles {...props} target={{ relative: "other.csv" }} />);
  await waitFor(() =>
    expect(screen.getByLabelText<HTMLInputElement>("Filter rows").value).toBe(""),
  );
  pane.rerender(<WorkspaceFiles {...props} target={{ relative: path }} />);
  await waitFor(() =>
    expect(screen.getByLabelText<HTMLInputElement>("Filter rows").value).toBe("01"),
  );
  pane.rerender(<WorkspaceFiles {...props} viewId="other-view" />);
  await waitFor(() =>
    expect(screen.getByLabelText<HTMLInputElement>("Filter rows").value).toBe(""),
  );
  expect(writes()).toEqual([]);
});

it("never treats a truncated prefix as an editable dataset or a source for a review note", async () => {
  local.invoke.mockImplementation(async (op) => {
    if (op === "project_list_dir") return [];
    if (op === "project_read_file")
      return { kind: "text", text: initial, truncated: true, size: 1500000 };
    throw Error("Unexpected operation");
  });
  render(<WorkspaceFiles {...props} />);
  await screen.findByText(/first 1 MiB read-only/);
  expect(screen.queryByRole("grid")).toBeNull();
  fireEvent.click(await screen.findByRole("status"));
  expect(local.review).not.toHaveBeenCalled();
  expect(
    local.invoke.mock.calls.every(([op]) => ["project_list_dir", "project_read_file"].includes(op)),
  ).toBe(true);
  expect(writes()).toEqual([]);
});

it("opens only explicit credential-free web links, keeps other schemes inert, and retains cell editing", async () => {
  const url = "https://example.org/docs?q=1#table";
  disk = [
    "url",
    url,
    "file:///Users/hidden",
    "javascript:alert(1)",
    "https://user:pass@example.org",
    "https://bad\\host",
    "https://example.org/\u202ehidden",
    "https://",
    "www.example.org",
  ].join("\n");
  local.open.mockResolvedValue(undefined);
  render(<WorkspaceFiles {...props} />);
  const grid = await screen.findByRole("grid", { name: "CSV editor" });
  const link = await screen.findByRole("button", { name: url });
  expect(grid.querySelectorAll("a, button")).toHaveLength(1);
  expect(local.open).not.toHaveBeenCalled();
  fireEvent.click(link);
  expect(local.open).toHaveBeenCalledExactlyOnceWith(url);
  fireEvent.doubleClick(grid.querySelector('[data-csv-row="1"][data-csv-column="0"]')!);
  expect((await screen.findByLabelText<HTMLTextAreaElement>("Edit row 2, column 1")).value).toBe(
    url,
  );
  expect(writes()).toEqual([]);
});

it("restores numeric column widths across views of this checkout but keeps filters and paths private", async () => {
  const scope = JSON.stringify(["alice", "profile", "main", "studio"]);
  const localProps = { ...props, scope };
  const pane = render(<WorkspaceFiles {...localProps} />);
  const resize = () => screen.getByLabelText("Resize column 1");
  const width = () => resize().getAttribute("aria-valuenow");
  await screen.findByLabelText("Resize column 1");
  expect(width()).toBe("80");
  fireEvent.keyDown(resize(), { key: "ArrowRight" });
  expect(width()).toBe("88");
  fireEvent.change(screen.getByLabelText("Filter rows"), { target: { value: "private search" } });
  const store = () => localStorage.getItem("misty.device:shell.dataset-widths.v1") ?? "";
  await waitFor(() => expect(store()).toContain('"0":88'));
  for (const value of [scope, path, owner.root, "alice", "studio", "private search", "profile"])
    expect(store()).not.toContain(value);
  pane.unmount();
  const other = render(<WorkspaceFiles {...localProps} root="/other" />);
  await screen.findByLabelText("Resize column 1");
  expect(width()).toBe("80");
  fireEvent.keyDown(resize(), { key: "ArrowRight", shiftKey: true });
  await waitFor(() => expect(store()).toContain('"0":120'));
  other.unmount();
  render(<WorkspaceFiles {...localProps} viewId="view2" />);
  await waitFor(() => expect(width()).toBe("88"));
  expect(screen.getByLabelText<HTMLInputElement>("Filter rows").value).toBe("");
  fireEvent.keyDown(resize(), { key: "Home" });
  await waitFor(() => expect(store()).not.toContain('"0":88'));
  expect(store()).toContain('"0":120');
  expect(writes()).toEqual([]);
});

const revision = "b".repeat(64);
const snapshot = {
  kind: "text" as const,
  text: "A\n",
  truncated: true,
  size: 2 * 1024 * 1024,
  rangeRevision: revision,
  mtimeMs: 0,
};
it("rejects invalid lengths and old or mismatched host capabilities before any read", async () => {
  for (const file of [
    { ...snapshot, rangeRevision: undefined },
    { ...snapshot, rangeRevision: "invalid" },
    { ...snapshot, truncated: false },
    { ...snapshot, size: 100 * 1024 * 1024 + 1 },
  ]) {
    expect(canPageDataset(path, file)).toBe(false);
    await expect(readDatasetRange(owner, path, file, 0, 1)).rejects.toThrow();
  }
  for (const relative of ["../x.csv", "test.txt", ".git/data.csv", "/secret.csv"]) {
    await expect(readDatasetRange(owner, relative, snapshot, 0, 1)).rejects.toThrow();
  }
  for (const [offset, length] of [
    [-1, 1],
    [1, 0],
    [0, 256 * 1024 + 1],
    [snapshot.size, 1],
    [0, 1.2],
  ] as const) {
    await expect(readDatasetRange(owner, path, snapshot, offset, length)).rejects.toThrow();
  }
  expect(local.invoke).not.toHaveBeenCalled();
});

it("indexes an approved large table, loads the final row by scroll, and refuses stale cached pages until reloaded", async () => {
  const header = "id;link\r\n";
  const content =
    header +
    Array.from({ length: 18000 }, (_, i) => String(i) + ";" + "x".repeat(60)).join("\r\n") +
    "\r\nend;https://example.net/last";
  const bytes = new TextEncoder().encode(content);
  const text = content.slice(0, 1024 * 1024);
  let stale = false;
  const reads: { offset: number; length: number; revision: string }[] = [];
  local.open.mockResolvedValue(undefined);
  local.invoke.mockImplementation(async (op, args) => {
    if (op === "project_list_dir") return [];
    if (op === "project_read_file") return { ...snapshot, text, size: bytes.length };
    if (op === "project_read_bytes") {
      if (
        args.account !== "alice" ||
        args.workspaceRoot !== owner.root ||
        args.path !== owner.root + "/" + path
      )
        throw Error("wrong scope");
      if (stale) throw Error("/secret/host/path.csv");
      reads.push(args.range);
      return bytes.slice(args.range.offset, args.range.offset + args.range.length).buffer;
    }
    throw Error("Unexpected operation");
  });
  render(<WorkspaceFiles {...props} />);
  const table = await screen.findByRole("table");
  expect(table.getAttribute("aria-rowcount")).toBe("18002");
  expect(screen.queryByRole("grid")).toBeNull();
  const scroll = screen.getByTestId("csv-scroll");
  fireEvent.scroll(scroll, { target: { scrollTop: 17996 * 28 } });
  const link = await screen.findByRole("button", { name: "https://example.net/last" });
  expect(local.open).not.toHaveBeenCalled();
  fireEvent.click(link);
  expect(local.open).toHaveBeenCalledExactlyOnceWith("https://example.net/last");
  expect(reads.length).toBeGreaterThan(4);
  expect(
    reads.every(
      (range) =>
        range.revision === revision &&
        range.length <= 256 * 1024 &&
        range.offset + range.length <= bytes.length,
    ),
  ).toBe(true);
  stale = true;
  fireEvent.scroll(scroll, { target: { scrollTop: 0 } });
  const alert = await screen.findByRole("alert");
  expect(alert.textContent).not.toContain("/secret");
  expect(screen.queryByRole("table")).toBeNull();
  stale = false;
  fireEvent.click(screen.getByRole("button", { name: "Reload" }));
  await screen.findByRole("table");
  fireEvent.click(screen.getByRole("radio", { name: "Source" }));
  await screen.findByText(/first 1 MiB read-only/);
  expect(screen.queryByRole("table")).toBeNull();
  expect(writes()).toEqual([]);
  expect(draft()).toBeUndefined();
});
