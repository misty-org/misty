import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry, SourceStat } from "@/features/files";
import { filesAPI, resetAgents } from "./tests/agents";
import { answer, flush, invoke, refuse, resetNative, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/features/agents", () => import("./tests/agents"));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), ...ui }));
const picking = vi.hoisted(() => ({ pickPaths: vi.fn(async () => [] as string[]) }));
vi.mock("@/shared/lib/file_pick", () => picking);

import type { FilesDialogs, NameAsk } from "./dialogs/UseFilesDialogs";
import { canCreateIn, canPasteIn, createFileActions, type ActionDeps } from "./file_actions";
import { diskItem, projectItem, sourceItem, trashedItem, type FilesPlace } from "./model";
import { createBrowserStore } from "./store/browser_store";
import { usePlacesStore } from "./use_files_places";
import type { TransferWhere } from "./transfers";

const entry = (path: string, more: Partial<FileEntry> = {}): FileEntry => ({
  name: path.split("/").pop() ?? path,
  path,
  kind: "file",
  size: 1,
  modifiedMs: 1,
  createdMs: 0,
  hidden: false,
  ...more,
});
const stat = (path: string, more: Partial<SourceStat> = {}): SourceStat => ({
  path,
  name: path.split("/").pop() ?? path,
  folder: false,
  size: 1,
  modified: 1,
  ...more,
});
const file = (path: string, more: Partial<FileEntry> = {}) => diskItem(entry(path, more));
const dir = (path: string) => file(path, { kind: "folder" });
const remote = (path: string, writable = true, more: Partial<SourceStat> = {}) =>
  sourceItem("cloud", stat(path, more), writable);

function dialogs() {
  const asked: { name?: NameAsk } = {};
  const api = {
    name: vi.fn((ask: NameAsk) => (asked.name = ask)),
    conflicts: vi.fn(async () => ({}) as Record<string, "replace">),
    batchRename: vi.fn(),
    compare: vi.fn(),
    duplicates: vi.fn(),
    lend: vi.fn(),
    arrange: vi.fn(),
    attributes: vi.fn(),
    sizes: vi.fn(),
    addLocation: vi.fn(),
    confirm: vi.fn(async (options: { onConfirm?: () => Promise<unknown> }) => {
      await options.onConfirm?.();
      return true;
    }),
  };
  return { api, asked };
}

function setup(
  place: FilesPlace = { kind: "disk", path: "/here" },
  more: Partial<ActionDeps> = {},
) {
  const store = createBrowserStore(place, true);
  const { api, asked } = dialogs();
  const run = vi.fn(
    async (_label: string, work: (opId: string) => Promise<unknown>, _where?: TransferWhere) =>
      work("op1"),
  );
  const changed = vi.fn();
  const deps: ActionDeps = {
    store,
    granted: true,
    run: run as never,
    ask: () => api as unknown as FilesDialogs,
    changed,
    ...more,
  };
  const actions = createFileActions(deps);
  const selected = () => [...store.getState().selected];
  return { actions, store, api, asked, run, changed, selected };
}

const errors = () =>
  ui.notify.mock.calls.map(([notice]) => (notice as { message: string }).message);

beforeEach(() => {
  resetNative();
  resetAgents();
  ui.notify.mockClear();
  picking.pickPaths.mockReset();
  picking.pickPaths.mockResolvedValue([]);
});

describe("where things can be made", () => {
  it("pastes into folders on disk once granted, or in a project", () => {
    expect(canPasteIn({ kind: "disk", path: "/a" }, true)).toBe(true);
    expect(canPasteIn({ kind: "disk", path: "/a" }, false)).toBe(false);
    expect(canPasteIn({ kind: "project", root: "/p", path: "/p" }, false)).toBe(true);
    expect(canPasteIn({ kind: "recent" }, true)).toBe(false);
    const writable = { kind: "source", source: "s", name: "S", path: "", writable: true } as const;
    expect(canCreateIn(writable, false)).toBe(true);
    expect(canCreateIn({ ...writable, writable: false }, true)).toBe(false);
  });
});

describe("copying and moving", () => {
  it("transfers on disk, asks about clashes and selects what lands here", async () => {
    const { actions, api, run, changed, selected } = setup();
    answer("op:files.conflicts", [{ source: "/a/x", existing: entry("/here/x") }]);
    api.conflicts.mockResolvedValueOnce({ "/a/x": "replace" });
    answer("files_transfer", { created: ["/here/x", "/here/y"], failed: [], cancelled: false });
    await actions.transfer("copy", ["/a/x", "/a/y"], "/here");
    expect(api.conflicts).toHaveBeenCalledWith(
      [{ source: "/a/x", existing: entry("/here/x") }],
      "copy",
    );
    expect(sent("files_transfer")).toEqual([
      {
        op: "copy",
        sources: ["/a/x", "/a/y"],
        dir: "/here",
        resolutions: { "/a/x": "replace" },
        opId: "op1",
      },
    ]);
    expect(run.mock.calls[0][0]).toBe("Copying");
    expect(run.mock.calls[0][2]).toEqual({
      from: "/a",
      to: "/here",
      items: 2,
      queuedNatively: true,
    });
    expect(selected()).toEqual(["/here/x", "/here/y"]);
    expect(changed).toHaveBeenCalled();
  });

  it("stops when the person cancels the clash question", async () => {
    const { actions, api } = setup();
    answer("op:files.conflicts", [{ source: "/a/x", existing: entry("/b/x") }]);
    api.conflicts.mockResolvedValueOnce(null as never);
    await actions.transfer("move", ["/a/x"], "/b");
    expect(sent("files_transfer")).toEqual([]);
  });

  it("skips a move into the folder it is already in", async () => {
    const { actions } = setup();
    await actions.transfer("move", ["/here/x"], "/here");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("says which items failed and when the whole move fails", async () => {
    const { actions } = setup();
    answer("op:files.conflicts", []);
    answer("files_transfer", {
      created: [],
      failed: [{ path: "/a/x", error: "locked" }],
      cancelled: false,
    });
    await actions.transfer("move", ["/a/x"], "/b");
    answer("files_transfer", {
      created: [],
      failed: [
        { path: "/a/x", error: "locked" },
        { path: "/a/y", error: "locked" },
      ],
      cancelled: false,
    });
    await actions.transfer("copy", ["/a/x", "/a/y"], "/b");
    refuse("op:files.conflicts", "");
    await actions.transfer("move", ["/a/x"], "/b");
    expect(errors()).toEqual([
      "x couldn't be moved: locked",
      "2 items couldn't be copied.",
      "Couldn't move.",
    ]);
  });

  it("pastes one by one without the disk grant", async () => {
    const { actions, changed } = setup(
      { kind: "project", root: "/p", path: "/p" },
      { granted: false },
    );
    filesAPI.paste.mockRejectedValueOnce(new Error("no"));
    await actions.transfer("copy", ["/a/x", "/a/y"], "/p");
    expect(filesAPI.paste.mock.calls).toEqual([
      ["/a/x", "/p"],
      ["/a/y", "/p"],
    ]);
    expect(errors()).toEqual(["no"]);
    expect(changed).toHaveBeenCalled();
  });

  it("drops items from other places into a folder and folders into other places", async () => {
    const { actions, run, selected } = setup();
    answer("sources_transfer", { created: ["/here/r"], failed: [], cancelled: false });
    answer("op:files.conflicts", []);
    answer("files_transfer", { created: ["/here/l"], failed: [], cancelled: false });
    await actions.drop([remote("d/r"), file("/a/l")], { dir: "/here" }, false);
    expect(sent("sources_transfer")[0]).toEqual({
      direction: { direction: "download", source: "cloud", paths: ["d/r"], dir: "/here" },
      opId: "op1",
    });
    expect(sent("files_transfer")[0]).toMatchObject({ op: "move", sources: ["/a/l"] });
    expect(selected()).toEqual(["/here/l"]);
    await actions.drop([file("/a/l"), file("/a/m")], { source: "cloud", path: "up" }, true);
    expect(sent("sources_transfer")[1]).toEqual({
      direction: { direction: "upload", source: "cloud", folder: "up", paths: ["/a/l", "/a/m"] },
      opId: "op1",
    });
    expect(run.mock.calls.at(-1)?.[2]).toMatchObject({ from: "/a", to: "up", items: 2 });
    await actions.drop([remote("x")], { source: "cloud", path: "up" }, true);
    expect(sent("sources_transfer")).toHaveLength(2);
  });

  it("drops into a folder by its kind", async () => {
    const { actions } = setup();
    answer("op:files.conflicts", []);
    answer("files_transfer", { created: [], failed: [], cancelled: false });
    answer("sources_transfer", {
      created: [],
      failed: [{ path: "a", error: "e" }],
      cancelled: false,
    });
    actions.dropInto({ kind: "disk", path: "/t" }, [file("/a/x")], true);
    actions.dropInto(
      { kind: "source", source: "cloud", name: "C", path: "in", writable: true },
      [file("/a/x")],
      true,
    );
    actions.dropInto({ kind: "recent" }, [file("/a/x")], true);
    await flush();
    await flush();
    expect(sent("files_transfer")[0]).toMatchObject({ op: "copy", dir: "/t" });
    expect(sent("sources_transfer")).toHaveLength(1);
    expect(errors()).toEqual(["a couldn't be copied: e"]);
  });

  it("sends files to another computer", async () => {
    const { actions, run } = setup();
    answer("sources_transfer", { created: [], failed: [], cancelled: false });
    actions.sendTo([file("/a/x")], { device: "d1", name: "Studio" });
    actions.sendTo([remote("x")], { device: "d1", name: "Studio" });
    await flush();
    expect(run.mock.calls[0][0]).toBe("Sending to Studio");
    expect(sent("sources_transfer")).toEqual([
      {
        direction: { direction: "send", device: "d1", computer: "Studio", paths: ["/a/x"] },
        opId: "op1",
      },
    ]);
  });

  it("says when copying from another place fails", async () => {
    const { actions } = setup();
    refuse("sources_transfer", "offline");
    await actions.drop([file("/a/x")], { source: "cloud", path: "" }, true);
    expect(errors()).toEqual(["offline"]);
  });
});

describe("opening", () => {
  it("goes into folders, hands files to a picker, and quick-looks found moments", () => {
    const { actions, store } = setup();
    actions.open(dir("/here/sub"));
    expect(store.getState().place).toEqual({ kind: "disk", path: "/here/sub" });
    const pick = vi.fn();
    setup(undefined, { pick }).actions.open(file("/a/x"));
    expect(pick).toHaveBeenCalledWith([file("/a/x")]);
    const quick = setup();
    const found = { ...file("/a/v.mp4"), found: { snippet: "hi", atMs: 30 } };
    quick.actions.open(found);
    expect(quick.store.getState().quick).toBe(found);
    const project = setup({ kind: "project", root: "/p", path: "/p" });
    const inProject = projectItem("/p", { name: "a.md", isDir: false, size: 1, mtimeMs: 1 });
    project.actions.open(inProject);
    expect(project.store.getState().quick).toBe(inProject);
  });

  it("opens a file, noting it as recent, and asks before running an app", async () => {
    const { actions, api } = setup();
    answer("files_open", (args: Record<string, unknown>) => {
      if (!args.confirmed) throw new Error("needs-confirm: Tool.app");
    });
    actions.open(file("/a/Tool.app"));
    await flush();
    expect(api.confirm).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Open “Tool.app”?", confirmLabel: "Open" }),
    );
    await flush();
    expect(sent("files_open")).toEqual([
      { paths: ["/a/Tool.app"], confirmed: false },
      { paths: ["/a/Tool.app"], confirmed: true },
    ]);
    expect(sent("op:files.note_recent")).toEqual([{ path: "/a/Tool.app" }]);
  });

  it("says when a file can't open", async () => {
    const { actions } = setup();
    refuse("files_open", "");
    actions.open(file("/a/x.txt"));
    await flush();
    expect(errors()).toEqual(["x.txt couldn't open."]);
  });

  it("opens a copy of a file from another place and opens with a chosen app", async () => {
    const { actions } = setup();
    answer("sources_open_copy", "/tmp/r.txt");
    actions.open(remote("d/r.txt"));
    actions.openWith(file("/a/x.txt"), "Editor");
    actions.openWith(remote("d/r.txt"), "Editor");
    await flush();
    await flush();
    expect(sent("files_open")).toEqual([{ paths: ["/tmp/r.txt"], confirmed: false }]);
    expect(sent("files_open_with")).toEqual([
      { path: "/a/x.txt", app: "Editor", confirmed: false },
    ]);
  });
});

describe("naming", () => {
  it("renames, asking before it replaces an item of that name", async () => {
    const { actions, asked, api, selected, changed } = setup();
    answer("op:files.rename", () => {
      throw new Error("exists:b.txt");
    });
    actions.rename(file("/here/a.txt"));
    expect(asked.name?.title).toBe("Rename file");
    await asked.name?.onConfirm("a.txt");
    expect(sent("op:files.rename")).toEqual([]);
    await asked.name?.onConfirm("b.txt");
    expect(api.confirm).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Replace “b.txt”?" }),
    );
    expect(changed).not.toHaveBeenCalled();
    answer("op:files.rename", entry("/here/b.txt"));
    actions.rename(dir("/here/d"));
    expect(asked.name?.title).toBe("Rename folder");
    await asked.name?.onConfirm("e");
    expect(selected()).toEqual(["/here/b.txt"]);
  });

  it("passes other rename errors to the dialog and skips what can't be renamed", async () => {
    const { actions, asked, api } = setup();
    refuse("op:files.rename", "denied");
    actions.rename(file("/here/a"));
    await expect(asked.name?.onConfirm("b")).rejects.toThrow("denied");
    api.name.mockClear();
    actions.rename(remote("r", false));
    actions.rename(
      trashedItem({
        id: "t",
        name: "t",
        originalPath: "",
        trashedPath: "",
        trashedAt: 0,
        kind: "file",
        size: 0,
      }),
    );
    expect(api.name).not.toHaveBeenCalled();
  });

  it("creates a folder or file where it can", async () => {
    const { actions, asked, selected } = setup();
    answer("op:files.create_folder", entry("/here/untitled folder"));
    actions.create("folder");
    expect(asked.name).toMatchObject({ title: "New folder", initial: "untitled folder" });
    await asked.name?.onConfirm("untitled folder");
    expect(selected()).toEqual(["/here/untitled folder"]);
    const nowhere = setup({ kind: "recent" });
    nowhere.actions.create("file");
    expect(nowhere.api.name).not.toHaveBeenCalled();
  });

  it("adds a new tag to items, refusing an empty name", async () => {
    const { actions, asked } = setup();
    actions.newTag([file("/a/x")]);
    await expect(asked.name?.onConfirm("  ")).rejects.toThrow("A tag needs a name.");
    await asked.name?.onConfirm(" Work ");
    await flush();
    expect(sent("op:files.set_tags")).toEqual([
      { paths: ["/a/x"], tags: [{ name: "Work", color: 0 }] },
    ]);
  });

  it("goes to a typed folder, reading ~ as home", async () => {
    const { actions, asked, store } = setup();
    answer("op:files.info", (input: Record<string, unknown>) =>
      input.path === "/Users/me/Docs"
        ? { entry: entry("/Users/me/Docs", { kind: "folder" }) }
        : input.path === "/Users/me/a.txt"
          ? { entry: entry("/Users/me/a.txt") }
          : (() => {
              throw new Error("missing");
            })(),
    );
    actions.goToFolder("/Users/me");
    expect(asked.name?.initial).toBe("/here");
    await asked.name?.onConfirm("~/Docs");
    expect(store.getState().place).toEqual({ kind: "disk", path: "/Users/me/Docs" });
    await expect(asked.name?.onConfirm("~/a.txt")).rejects.toThrow("a.txt isn't a folder.");
    await expect(asked.name?.onConfirm("/nowhere")).rejects.toThrow("There's no folder there.");
    actions.goToFolder(undefined);
    await expect(asked.name?.onConfirm("~")).rejects.toThrow("Write the folder's full path.");
    const ungranted = setup(undefined, { granted: false });
    ungranted.actions.goToFolder("/Users/me");
    expect(ungranted.api.name).not.toHaveBeenCalled();
  });
});

describe("item actions", () => {
  it("duplicates on disk or through the project", async () => {
    const { actions, selected } = setup();
    answer("op:files.duplicate", ["/a/x copy"]);
    actions.duplicate([file("/a/x")]);
    await flush();
    expect(selected()).toEqual(["/a/x copy"]);
    const project = setup({ kind: "project", root: "/p", path: "/p" }, { granted: false });
    project.actions.duplicate([
      projectItem("/p", { name: "a", isDir: false, size: 0, mtimeMs: 0 }),
    ]);
    await flush();
    expect(project.selected()).toEqual(["/p/a copy"]);
  });

  it("zips, expands and makes aliases, selecting what they made", async () => {
    const { actions, selected, run } = setup();
    answer("op:files.compress", "/a/Archive.zip");
    answer("op:files.extract", "/a/x");
    answer("op:files.make_link", "/a/x alias");
    actions.compress([file("/a/x"), file("/a/y")]);
    await flush();
    expect(selected()).toEqual(["/a/Archive.zip"]);
    expect(run.mock.calls[0][2]).toEqual({ from: "/a", to: "/a", items: 2 });
    actions.extract(file("/a/x.zip"));
    await flush();
    expect(selected()).toEqual(["/a/x"]);
    actions.makeAlias(file("/a/x"));
    await flush();
    expect(selected()).toEqual(["/a/x alias"]);
    actions.compress([remote("r")]);
    actions.extract(remote("r"));
    actions.makeAlias(remote("r"));
    expect(run).toHaveBeenCalledTimes(2);
  });

  it("says when zipping fails", async () => {
    const { actions } = setup();
    refuse("op:files.compress", "");
    actions.compress([file("/a/x")]);
    await flush();
    expect(errors()).toEqual(["Couldn't zip."]);
  });

  it("exports an archive where the person picks", async () => {
    const { actions, run } = setup();
    picking.pickPaths.mockResolvedValueOnce(["/out"]);
    answer("files_export", { created: ["/out/x.zip"], failed: [], cancelled: false });
    actions.exportArchive(dir("/a/x"));
    await flush();
    await flush();
    expect(sent("files_export")).toEqual([
      { from: { kind: "disk", path: "/a/x" }, to: "/out", opId: "op1" },
    ]);
    picking.pickPaths.mockResolvedValueOnce(["/out"]);
    actions.exportArchive(remote("d", true, { folder: true }));
    await flush();
    await flush();
    expect(sent("files_export")[1]).toMatchObject({
      from: { kind: "place", source: "cloud", path: "d" },
    });
    actions.exportArchive(dir("/a/y"));
    await flush();
    actions.exportArchive(projectItem("/p", { name: "d", isDir: true, size: 0, mtimeMs: 0 }));
    expect(run).toHaveBeenCalledTimes(2);
  });

  it("tags items here and in other places", async () => {
    const { actions } = setup();
    const red = { name: "Red", color: 6 };
    actions.tag(
      [
        file("/a/x", { tags: [red, { name: "Work", color: 0 }] }),
        remote("r"),
        trashedItem({
          id: "t",
          name: "t",
          originalPath: "",
          trashedPath: "",
          trashedAt: 0,
          kind: "file",
          size: 0,
        }),
      ],
      red,
      false,
    );
    await flush();
    expect(sent("op:files.set_tags")).toEqual([
      { paths: ["/a/x"], tags: [{ name: "Work", color: 0 }] },
    ]);
    expect(sent("sources_set_tags")).toEqual([{ id: "cloud", paths: ["r"], tags: [] }]);
  });

  it("stars, shares, copies paths and reveals", async () => {
    const { actions } = setup();
    const write = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: write },
    });
    actions.star([file("/a/x")], true);
    actions.share([file("/a/x")]);
    actions.share([remote("r")]);
    actions.copyPath([file("/a/x"), remote("r")]);
    actions.reveal(file("/a/x"));
    await flush();
    expect(sent("op:files.star")).toEqual([{ paths: ["/a/x"], on: true }]);
    expect(sent("files_share")).toEqual([{ paths: ["/a/x"], x: 0, y: 0 }]);
    expect(write).toHaveBeenCalledWith("/a/x\nr");
    expect(sent("files_reveal")).toEqual([{ path: "/a/x" }]);
    refuse("files_share", "");
    refuse("files_reveal", "");
    actions.share([file("/a/x")]);
    actions.reveal(file("/a/x"));
    actions.star([file("/a/x")], false);
    refuse("op:files.star", "");
    actions.star([file("/a/x")], false);
    await flush();
    expect(errors()).toEqual(["Couldn't share.", "Couldn't show it.", "Couldn't unstar."]);
  });

  it("copies and cuts to the clipboard, marking cut items", async () => {
    const { actions, store } = setup();
    actions.clip([file("/a/x")], true);
    expect([...store.getState().cut]).toEqual(["/a/x"]);
    actions.clip([remote("r")], false);
    await flush();
    expect(sent("files_clipboard_set")).toEqual([{ paths: ["/a/x"], cut: true }]);
    const ungranted = setup({ kind: "project", root: "/p", path: "/p" }, { granted: false });
    ungranted.actions.clip(
      [projectItem("/p", { name: "a", isDir: false, size: 0, mtimeMs: 0 })],
      false,
    );
    expect(filesAPI.clipboardSetFiles).toHaveBeenCalledWith(["/p/a"]);
  });

  it("pastes the clipboard, moving cut items and clearing the cut", async () => {
    const { actions, store, selected } = setup();
    store.getState().setCut(["/a/x"]);
    answer("files_clipboard", { paths: ["/a/x"], cut: true });
    answer("op:files.conflicts", []);
    answer("files_transfer", { created: ["/here/x"], failed: [], cancelled: false });
    await actions.paste();
    expect(sent("files_transfer")[0]).toMatchObject({ op: "move", dir: "/here" });
    expect(store.getState().cut.size).toBe(0);
    expect(selected()).toEqual(["/here/x"]);
    refuse("files_clipboard", "empty");
    await actions.paste();
    expect(sent("files_transfer")).toHaveLength(1);
    await setup({ kind: "recent" }).actions.paste();
  });

  it("pastes through the project without the disk grant", async () => {
    const { actions, selected } = setup(
      { kind: "project", root: "/p", path: "/p" },
      { granted: false },
    );
    filesAPI.pasteClipboard.mockResolvedValueOnce({
      created: [{ path: "/p/x", isDir: false }],
      failed: ["/a/y"],
    });
    await actions.paste();
    expect(selected()).toEqual(["/p/x"]);
    expect(errors()).toEqual(["1 item couldn't be pasted."]);
    filesAPI.pasteClipboard.mockRejectedValueOnce(new Error("no clipboard"));
    await actions.paste();
    expect(errors()).toEqual(["1 item couldn't be pasted.", "no clipboard"]);
  });
});

describe("the Trash", () => {
  it("moves items to the Trash by where they are", async () => {
    const { actions, changed } = setup();
    answer("op:files.trash", []);
    answer("sources_trash", [{ path: "r", error: "read only" }]);
    await actions.trash([]);
    await actions.trash([file("/a/x"), remote("r"), remote("ro", false)]);
    expect(sent("op:files.trash")).toEqual([{ paths: ["/a/x"] }]);
    expect(sent("sources_trash")).toEqual([{ id: "cloud", paths: ["r"] }]);
    expect(errors()).toEqual(["r couldn't be moved to the Trash: read only"]);
    expect(changed).toHaveBeenCalledTimes(1);
  });

  it("deletes immediately only after asking", async () => {
    const { actions, api } = setup();
    answer("op:files.delete_now", []);
    actions.deleteNow([file("/a/x"), file("/a/y")]);
    await flush();
    expect(api.confirm).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Delete 2 items immediately?" }),
    );
    expect(sent("op:files.delete_now")).toEqual([{ paths: ["/a/x", "/a/y"] }]);
    answer("op:files.delete_now", [{ path: "/a/x", error: "busy" }]);
    let failure: unknown;
    api.confirm.mockImplementationOnce(async (options) => {
      await options.onConfirm?.().catch((cause: unknown) => (failure = cause));
      return false;
    });
    actions.deleteNow([file("/a/x")]);
    await flush();
    expect(failure).toEqual(new Error("busy"));
    api.confirm.mockClear();
    setup(undefined, { granted: false }).actions.deleteNow([file("/a/x")]);
    actions.deleteNow([remote("r")]);
    expect(api.confirm).not.toHaveBeenCalled();
  });

  it("puts items back and deletes them from the Trash for good", async () => {
    const { actions, api } = setup({ kind: "trash" });
    const binned = trashedItem({
      id: "t1",
      name: "old",
      originalPath: "/a/old",
      trashedPath: "/T/old",
      trashedAt: 0,
      kind: "file",
      size: 0,
    });
    answer("op:files.put_back", {
      created: [],
      failed: [{ path: "/a/old", error: "exists" }],
      cancelled: false,
    });
    actions.putBack([binned]);
    await flush();
    expect(errors()).toEqual(["old couldn't be put back: exists"]);
    answer("op:files.delete_trashed", []);
    actions.deleteFromTrash([binned]);
    await flush();
    expect(api.confirm).toHaveBeenCalledWith(expect.objectContaining({ title: "Delete “old”?" }));
    expect(sent("op:files.delete_trashed")).toEqual([{ ids: ["t1"] }]);
    answer("op:files.delete_trashed", [{ path: "/T/old", error: "nope" }]);
    let failure: unknown;
    api.confirm.mockImplementationOnce(async (options) => {
      await options.onConfirm?.().catch((cause: unknown) => (failure = cause));
      return false;
    });
    actions.deleteFromTrash([binned]);
    await flush();
    expect(failure).toEqual(new Error("nope"));
  });
});

describe("dialogs it opens", () => {
  it("opens each tool's dialog with what it needs", async () => {
    const { actions, api, selected, changed } = setup();
    actions.batchRename([file("/a/x"), remote("r")]);
    expect(api.batchRename.mock.calls[0][0]).toEqual(["/a/x"]);
    api.batchRename.mock.calls[0][1](["/a/z"]);
    expect(selected()).toEqual(["/a/z"]);
    expect(changed).toHaveBeenCalled();
    actions.compare([file("/a/x"), file("/a/y")]);
    actions.compare([file("/a/x")]);
    expect(api.compare.mock.calls).toEqual([["/a/x", "/a/y"]]);
    actions.duplicates("/a");
    actions.organize("/a");
    actions.flatten("/a");
    actions.merge([dir("/a/m"), dir("/a/n")]);
    actions.merge([dir("/a/m")]);
    expect(api.duplicates).toHaveBeenCalledWith("/a");
    expect(api.arrange.mock.calls).toEqual([
      [{ kind: "organize", dir: "/a" }],
      [{ kind: "flatten", dir: "/a" }],
      [{ kind: "merge", folders: ["/a/m", "/a/n"] }],
    ]);
    actions.sizes("/a");
    expect(api.sizes).toHaveBeenCalledWith({ kind: "disk", path: "/a" });
    actions.attributes(file("/a/x"));
    actions.attributes(remote("r"));
    expect(api.attributes.mock.calls).toEqual([["/a/x"]]);
    actions.addLocation();
    expect(api.addLocation).toHaveBeenCalled();
  });

  it("lends local folders and folders in other places to an agent", () => {
    const { actions, api } = setup();
    usePlacesStore.setState({
      sourcePlaces: {
        sources: [
          {
            id: "cloud",
            kind: "bucket",
            name: "Bucket",
            origin: {
              type: "cloud",
              service: "s3",
              account: "https://acct/",
              root: "/root/",
              options: {},
            },
            contents: false,
            shared: false,
            availability: "live",
            createdAt: 0,
            indexedAt: null,
            records: 0,
            bytes: 0,
          },
        ],
        volumes: [],
        computers: [],
      },
    });
    actions.lend(file("/a/x"));
    actions.lend(dir("/a/d"));
    actions.lend(remote("photos/2026", true, { folder: true }));
    actions.lend(sourceItem("gone", stat("x", { folder: true }), true));
    expect(api.lend.mock.calls).toEqual([["/a/d"], ["s3://acct/root/photos/2026"]]);
  });

  it("applies an arranging plan as one operation", async () => {
    const { actions, run, changed } = setup();
    answer("files_arrange", {
      created: [],
      failed: [{ path: "/a/x", error: "e" }],
      cancelled: false,
    });
    await actions.applyPlan({ moves: [{}, {}] } as never, "Organize", "/a");
    expect(run.mock.calls[0][2]).toEqual({ to: "/a", items: 2, queuedNatively: true });
    expect(errors()).toEqual(["x couldn't be moved: e"]);
    expect(changed).toHaveBeenCalled();
  });

  it("refuses to ask when Files isn't open", () => {
    const { actions } = setup(undefined, { ask: () => null });
    expect(() => actions.addLocation()).toThrow("Files isn't open.");
  });
});
