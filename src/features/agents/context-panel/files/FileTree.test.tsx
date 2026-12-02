import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DirEntry } from "./files_api";

const api = vi.hoisted(() => ({
  listDir: vi.fn(),
  gitTreeStatus: vi.fn(),
  readFile: vi.fn(),
  createFile: vi.fn(),
  createDir: vi.fn(),
  rename: vi.fn(),
  trash: vi.fn(),
  duplicate: vi.fn(),
  reveal: vi.fn(),
  openInBrowser: vi.fn(),
  clipboardSnapshot: vi.fn(),
  clipboardSetFiles: vi.fn(),
  clipboardChangeCount: vi.fn(),
  paste: vi.fn(),
  pasteClipboard: vi.fn(),
  sendPath: vi.fn(),
}));
const db = await vi.hoisted(async () =>
  (await import("@/tests/fake_device_settings")).fakeDeviceSettings(),
);
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: db.invoke }));
vi.mock("./files_api", () => ({ filesAPI: api }));
vi.mock("./send_to_composer", () => ({ sendPathToComposer: api.sendPath }));
vi.mock("./file_index", () => ({ useFileIndex: { getState: () => ({ invalidate: () => {} }) } }));
vi.mock("./tree_preferences", async () => {
  const { create } = await import("zustand");
  return { useTreePreferences: create(() => ({ hideIgnored: false })) };
});

import { NoticeViewport } from "@misty/ui";
import { FileTree } from "./FileTree";
import { useFilesStore } from "./files_store";

const entry = (name: string, isDir = false): DirEntry => ({ name, isDir, size: 0, mtimeMs: 0 });
const listings: Record<string, DirEntry[]> = {
  "/repo": [entry("src", true), entry("README.md")],
  "/repo/src": [entry("app.ts")],
};

let rootCounter = 0;
let root = "";

function view(toolbar = false) {
  return render(
    <>
      <FileTree toolbar={toolbar ? {} : undefined} />
      <NoticeViewport />
    </>,
  );
}

const row = (name: string) => screen.getByText(name, { selector: "span" });

beforeEach(async () => {
  for (const fn of Object.values(api)) fn.mockReset();
  rootCounter += 1;
  root = `/repo${rootCounter}`;
  api.listDir.mockImplementation(
    async (path: string) => listings[path.replace(root, "/repo")] ?? [],
  );
  api.gitTreeStatus.mockResolvedValue({ repositories: [], fileColors: {} });
  api.readFile.mockResolvedValue({ kind: "text", text: "", size: 0, mtimeMs: 0, truncated: false });
  api.clipboardSnapshot.mockResolvedValue({ paths: [], changeCount: null });
  for (const fn of [
    api.createFile,
    api.createDir,
    api.rename,
    api.trash,
    api.reveal,
    api.openInBrowser,
  ])
    fn.mockResolvedValue(undefined);
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
    x: 0,
    y: 0,
    top: 0,
    left: 0,
    right: 300,
    bottom: 600,
    width: 300,
    height: 600,
    toJSON: () => ({}),
  } as DOMRect);
  Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
    configurable: true,
    get: () => 600,
  });
  Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
    configurable: true,
    get: () => 300,
  });
  useFilesStore.getState().setRoot(root);
});
afterEach(() => {
  cleanup();
  useFilesStore.getState().setRoot("");
});

describe("FileTree", () => {
  it("lists the folder, opens a file and expands a folder", async () => {
    view();
    expect(await screen.findByText("README.md")).toBeTruthy();
    fireEvent.click(row("README.md"));
    await vi.waitFor(() =>
      expect(useFilesStore.getState().activeFilePath).toBe(`${root}/README.md`),
    );
    fireEvent.click(row("src"));
    expect(await screen.findByText("app.ts")).toBeTruthy();
    expect(useFilesStore.getState().selectedPath).toBe(`${root}/src`);
  });

  it("adds a file's path to the chat", async () => {
    view();
    await screen.findByText("README.md");
    const buttons = screen.getAllByRole("button", { name: "Add to chat" });
    fireEvent.click(buttons[buttons.length - 1]!);
    expect(api.sendPath).toHaveBeenCalledWith(root, `${root}/README.md`, false);
  });

  it("makes a new file from a folder's menu", async () => {
    view();
    await screen.findByText("README.md");
    fireEvent.contextMenu(row("src"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "New file" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("New file")).toBeTruthy();
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "util.ts" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await vi.waitFor(() => expect(api.createFile).toHaveBeenCalledWith(`${root}/src/util.ts`));
  });

  it("refuses a name with a slash", async () => {
    view();
    await screen.findByText("README.md");
    fireEvent.contextMenu(row("src"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "New folder" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "a/b" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    expect(await screen.findByText("A name can't hold a slash.")).toBeTruthy();
    expect(api.createDir).not.toHaveBeenCalled();
  });

  it("renames a file", async () => {
    view();
    await screen.findByText("README.md");
    fireEvent.contextMenu(row("README.md"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rename" }));
    const field = await screen.findByLabelText("Name");
    expect((field as HTMLInputElement).value).toBe("README.md");
    fireEvent.change(field, { target: { value: "NOTES.md" } });
    fireEvent.click(screen.getByRole("button", { name: "Rename" }));
    await vi.waitFor(() =>
      expect(api.rename).toHaveBeenCalledWith(`${root}/README.md`, `${root}/NOTES.md`),
    );
  });

  it("moves a folder to the trash after asking", async () => {
    view();
    await screen.findByText("README.md");
    fireEvent.contextMenu(row("src"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Move to trash" }));
    expect(
      await screen.findByText("“src” and everything in it will be moved to the trash."),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Move to trash" }));
    await vi.waitFor(() => expect(api.trash).toHaveBeenCalledWith(`${root}/src`));
  });

  it("cancels the name dialog and the trash question", async () => {
    view();
    await screen.findByText("README.md");
    fireEvent.contextMenu(row("README.md"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Move to trash" }));
    expect(await screen.findByText("“README.md” will be moved to the trash.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    fireEvent.contextMenu(row("README.md"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Duplicate" }));
    await vi.waitFor(() => expect(api.duplicate).toHaveBeenCalledWith(`${root}/README.md`));
    expect(api.trash).not.toHaveBeenCalled();
  });

  it("offers the folder's own menu from the empty space and shows the toolbar", async () => {
    view(true);
    await screen.findByText("README.md");
    const tree = screen.getByRole("tree");
    const space = [...tree.children].find((child) => child.hasAttribute("data-state"))!;
    fireEvent.contextMenu(space);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Search in files" }));
    expect(useFilesStore.getState().searchRoot).toBe(root);
  });

  it("expands and collapses loaded folders from the keyboard", async () => {
    view();
    await screen.findByText("README.md");
    fireEvent.click(row("src"));
    await screen.findByText("app.ts");
    fireEvent.keyDown(screen.getByRole("tree"), { key: "ArrowLeft", altKey: true, shiftKey: true });
    await vi.waitFor(() => expect(screen.queryByText("app.ts")).toBeNull());
    fireEvent.keyDown(screen.getByRole("tree"), {
      key: "ArrowRight",
      altKey: true,
      shiftKey: true,
    });
    expect(await screen.findByText("app.ts")).toBeTruthy();
  });

  it("says why the folder couldn't be read and tries again", async () => {
    api.listDir.mockRejectedValueOnce(new Error("Permission denied"));
    useFilesStore.getState().setRoot(`${root}-x`);
    view();
    expect(await screen.findByText("Permission denied")).toBeTruthy();
    api.listDir.mockResolvedValue([entry("ok.txt")]);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("ok.txt")).toBeTruthy();
  });

  it("refreshes, searches and folds the tree from the root row's tools", async () => {
    view();
    await screen.findByText("README.md");
    fireEvent.click(row("src"));
    await screen.findByText("app.ts");
    fireEvent.click(screen.getByRole("button", { name: "Collapse all folders" }));
    await vi.waitFor(() => expect(screen.queryByText("app.ts")).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Expand loaded folders" }));
    expect(await screen.findByText("app.ts")).toBeTruthy();
    api.listDir.mockClear();
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    await vi.waitFor(() => expect(api.listDir).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("button", { name: "Search files" }));
    expect(useFilesStore.getState().searchRoot).toBe(root);
  });

  it("names a nested repository's branch and changes on its folder", async () => {
    const nested = `${root}-git`;
    api.listDir.mockImplementation(async (path: string) =>
      path === nested ? [entry("lib", true)] : [],
    );
    api.gitTreeStatus.mockResolvedValue({
      repositories: [{ path: `${nested}/lib`, branch: "main", changed: 2, untracked: 1 }],
      fileColors: {},
    });
    useFilesStore.getState().setRoot(nested);
    view();
    expect(await screen.findByLabelText("main, 2 changed, 1 new")).toBeTruthy();
  });
});
