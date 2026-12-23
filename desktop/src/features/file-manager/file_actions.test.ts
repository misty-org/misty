import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry, Source, SourceStat, TrashedItem } from "@/features/files";
import { answer, flush, invoke, refuse, resetNative, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), ...ui }));
const picking = vi.hoisted(() => ({ pickPaths: vi.fn(async () => [] as string[]) }));
vi.mock("@/shared/lib/file_pick", () => picking);

import type { FilesDialogs, NameAsk } from "./dialogs/UseFilesDialogs";
import { canCreateIn, canPasteIn, createFileActions, type ActionDeps } from "./file_actions";
import { diskItem, sourceItem, trashedItem, type FilesPlace } from "./model";
import { createBrowserStore } from "./store/browser_store";
import { setCut, useCut } from "./store/cut_store";
import type { TransferWhere } from "./transfers";
import { itemTrashWords } from "./trash_words";
import { usePlacesStore } from "./use_files_places";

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
    compareText: vi.fn(),
    archive: vi.fn(),
    putBack: vi.fn(async (): Promise<Record<string, "back" | "move" | "leave"> | null> => ({})),
    duplicates: vi.fn(),
    arrange: vi.fn(),
    attributes: vi.fn(),
    sizes: vi.fn(),
    addLocation: vi.fn(),
    trashReady: vi.fn(async () => true),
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
  const store = createBrowserStore(place);
  const { api, asked } = dialogs();
  const run = vi.fn(
    async (_label: string, work: (opId: string) => Promise<unknown>, _where?: TransferWhere) =>
      work("op1"),
  );
  const changed = vi.fn();
  const deps: ActionDeps = {
    store,
    run: run as never,
    ask: () => api as unknown as FilesDialogs,
    changed,
    next: () => undefined,
    ...more,
  };
  const actions = createFileActions(deps);
  const selected = () => [...store.getState().selected];
  return { actions, store, api, asked, run, changed, selected };
}

const place = (id: string, service: string): Source => ({
  id,
  kind: "cloud_drive",
  name: id,
  origin: { type: "cloud", service, account: "", root: "", options: {} },
  contents: false,
  availability: "live",
  createdAt: 0,
  indexedAt: null,
  records: 0,
  bytes: 0,
});
const havePlaces = (...sources: Source[]) =>
  usePlacesStore.setState({ sourcePlaces: { sources, volumes: [] } });

const errors = () =>
  ui.notify.mock.calls.map(([notice]) => (notice as { message: string }).message);

beforeEach(() => {
  resetNative();
  ui.notify.mockClear();
  havePlaces();
  picking.pickPaths.mockReset();
  picking.pickPaths.mockResolvedValue([]);
});

describe("where things can be made", () => {
  it("pastes into folders on disk and makes things in writable places", () => {
    expect(canPasteIn({ kind: "disk", path: "/a" })).toBe(true);
    expect(canPasteIn({ kind: "recent" })).toBe(false);
    const writable = { kind: "source", source: "s", name: "S", path: "", writable: true } as const;
    expect(canCreateIn(writable)).toBe(true);
    expect(canCreateIn({ ...writable, writable: false })).toBe(false);
    expect(canPasteIn(writable)).toBe(true);
    expect(canPasteIn({ ...writable, writable: false })).toBe(false);
    expect(canPasteIn({ ...writable, photos: true })).toBe(false);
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
      "/here",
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
      again: {
        kind: "bring",
        op: "copy",
        from: { device: null, paths: ["/a/x", "/a/y"] },
        into: { device: null, path: "/here" },
      },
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
    expect(sent("sources_transfer")[2]).toMatchObject({
      direction: { direction: "between", source: "cloud", paths: ["x"], to: "cloud", folder: "up" },
      op: "copy",
    });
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

  it("says when copying from another place fails", async () => {
    const { actions } = setup();
    refuse("sources_transfer", "offline");
    await actions.drop([file("/a/x")], { source: "cloud", path: "" }, true);
    expect(errors()).toEqual(["offline"]);
  });
});

describe("opening", () => {
  it("goes into folders", () => {
    const { actions, store } = setup();
    actions.open(dir("/here/sub"));
    expect(store.getState().place).toEqual({ kind: "disk", path: "/here/sub" });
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

describe("opening several", () => {
  it("opens every picked file, asking once when one can run", async () => {
    const { actions, api } = setup();
    answer("sources_open_copy", "/tmp/r");
    const answers = ["needs-confirm: y.sh"];
    answer("files_open", () => {
      const message = answers.shift();
      if (message) throw new Error(message);
      return undefined;
    });
    actions.openFiles([file("/a/x"), dir("/a/d"), file("/a/y.sh"), remote("r")]);
    await flush();
    await flush();
    expect(sent("files_open").map((each) => each.paths)).toEqual([
      ["/a/x", "/a/y.sh", "/tmp/r"],
      ["/a/x", "/a/y.sh", "/tmp/r"],
    ]);
    expect(sent("sources_open_copy")).toHaveLength(1);
    expect(api.confirm).toHaveBeenCalledTimes(1);
    actions.openFiles([dir("/a/d")]);
    await flush();
    expect(sent("files_open")).toHaveLength(2);
  });
});

describe("undoing", () => {
  it("reads the page again after a step, and after one that fails", async () => {
    const { actions, changed } = setup();
    answer("op:files.undo", {});
    await actions.undo();
    expect(changed).toHaveBeenCalledTimes(1);
    refuse("op:files.redo", "newer file there");
    await actions.redo();
    expect(changed).toHaveBeenCalledTimes(2);
    expect(errors()).toEqual(["newer file there"]);
  });
});

describe("naming", () => {
  it("renames, selecting the item under its new name", async () => {
    const { actions, asked, selected, changed } = setup();
    actions.rename(file("/here/a.txt"));
    expect(asked.name?.title).toBe("Rename file");
    await asked.name?.onConfirm("a.txt");
    expect(sent("op:files.rename")).toEqual([]);
    expect(changed).not.toHaveBeenCalled();
    answer("op:files.rename", entry("/here/b.txt"));
    actions.rename(dir("/here/d"));
    expect(asked.name?.title).toBe("Rename folder");
    await asked.name?.onConfirm("b.txt");
    expect(selected()).toEqual(["/here/b.txt"]);
  });

  it("passes a rename's error to the dialog and skips what can't be renamed", async () => {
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
});

describe("item actions", () => {
  it("duplicates, selecting the copies", async () => {
    const { actions, selected } = setup();
    answer("op:files.duplicate", ["/a/x copy"]);
    actions.duplicate([file("/a/x")]);
    await flush();
    expect(selected()).toEqual(["/a/x copy"]);
  });

  it("zips, expands and makes aliases, selecting what they made", async () => {
    const { actions, selected, run } = setup();
    answer("op:files.compress", "/a/Archive.zip");
    answer("op:files.extract", "/a/x");
    answer("op:files.make_link", "/a/x alias");
    actions.compress([file("/a/x"), file("/a/y")]);
    await flush();
    expect(selected()).toEqual(["/a/Archive.zip"]);
    expect(run.mock.calls[0][2]).toEqual({
      from: "/a",
      to: "/a",
      items: 2,
      again: { kind: "compress", paths: ["/a/x", "/a/y"] },
    });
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
    expect(errors()).toEqual(["Couldn't compress."]);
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

  it("keeps both of two tags given one after the other", async () => {
    const { actions } = setup();
    const [red, blue] = [
      { name: "Red", color: 6 },
      { name: "Blue", color: 4 },
    ];
    // The items are as the menu found them, so neither tag is on them yet.
    const [here, there] = [file("/a/x"), remote("r")];
    let written: unknown[] = [];
    answer("op:files.info", () => ({ entry: { ...entry("/a/x"), tags: written } }));
    answer("op:files.set_tags", (input: { tags: unknown[] }) => {
      written = input.tags;
      return null;
    });
    const first = actions.tag([here, there], red, true);
    const second = actions.tag([here, there], blue, true);
    expect(await Promise.all([first, second])).toEqual([true, true]);
    expect(written).toEqual([red, blue]);
    expect(sent("sources_set_tags").at(-1)).toMatchObject({ tags: [red, blue] });
    refuse("op:files.set_tags", "read only");
    expect(await actions.tag([here], red, false)).toBe(false);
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
    const { actions } = setup();
    actions.clip([file("/a/x")], true);
    expect([...useCut.getState().ids]).toEqual(["/a/x"]);
    actions.clip([remote("r")], false);
    await flush();
    expect(sent("files_clipboard_set")).toEqual([{ paths: ["/a/x"], cut: true }]);
  });

  it("pastes the clipboard, moving cut items and clearing the cut", async () => {
    const { actions, selected } = setup();
    setCut(["/a/x"]);
    answer("files_clipboard", { paths: ["/a/x"], cut: true });
    answer("op:files.conflicts", []);
    answer("files_transfer", { created: ["/here/x"], failed: [], cancelled: false });
    await actions.paste();
    expect(sent("files_transfer")[0]).toMatchObject({ op: "move", dir: "/here" });
    expect(useCut.getState().ids.size).toBe(0);
    expect(selected()).toEqual(["/here/x"]);
    refuse("files_clipboard", "empty");
    await actions.paste();
    expect(sent("files_transfer")).toHaveLength(1);
    await setup({ kind: "recent" }).actions.paste();
  });
});

describe("what was picked while an operation ran", () => {
  const made = ["/here/new"];
  const starts: [string, (actions: ReturnType<typeof setup>["actions"]) => unknown][] = [
    ["a copy", (actions) => actions.transfer("copy", ["/a/new"], "/here")],
    ["a paste", (actions) => actions.paste()],
    ["a download", (actions) => actions.drop([remote("new")], { dir: "/here" }, true)],
    ["a duplicate", (actions) => actions.duplicate([file("/here/x")])],
    ["a zip", (actions) => actions.compress([file("/here/x")])],
    ["an expansion", (actions) => actions.extract(file("/here/x.zip"))],
    ["an alias", (actions) => actions.makeAlias(file("/here/x"))],
  ];

  it.each(starts)("stays picked after %s", async (_name, start) => {
    const waiting: ((value: unknown) => void)[] = [];
    const later = () => new Promise((resolve) => waiting.push(resolve));
    const finish = async (value: unknown) => {
      await vi.waitFor(() => expect(waiting).toHaveLength(1));
      waiting.pop()?.(value);
      await flush();
    };
    answer("op:files.conflicts", []);
    answer("files_clipboard", { paths: ["/a/new"], cut: false });
    for (const command of ["files_transfer", "sources_transfer"]) answer(command, later);
    for (const command of ["duplicate", "compress", "extract", "make_link"])
      answer(`op:files.${command}`, later);
    const { actions, store, selected } = setup();
    const result = () => {
      const last = invoke.mock.calls.at(-1);
      if (last?.[0] !== "files_op") return { created: made, failed: [], cancelled: false };
      return last[1]?.name === "files.duplicate" ? made : made[0];
    };
    store.getState().select(["/here/x"]);
    start(actions);
    await vi.waitFor(() => expect(waiting).toHaveLength(1));
    await finish(result());
    expect(selected()).toEqual(made);
    start(actions);
    await vi.waitFor(() => expect(waiting).toHaveLength(1));
    store.getState().select(["/here/other"]);
    await finish(result());
    expect(selected()).toEqual(["/here/other"]);
  });

  it("keeps the marks of a newer cut when an older one is pasted", async () => {
    let finish: (value: unknown) => void = () => undefined;
    answer("files_clipboard", { paths: ["/a/x"], cut: true });
    answer("op:files.conflicts", []);
    answer("files_transfer", () => new Promise((resolve) => (finish = resolve)));
    const { actions } = setup();
    setCut(["/a/x"]);
    const pasted = actions.paste();
    await vi.waitFor(() => expect(sent("files_transfer")).toHaveLength(1));
    actions.clip([file("/a/y")], true);
    finish({ created: [], failed: [], cancelled: false });
    await pasted;
    expect([...useCut.getState().ids]).toEqual(["/a/y"]);
  });
});

describe("the Trash", () => {
  it("moves items to the Trash by where they are", async () => {
    const { actions, changed } = setup();
    answer("op:files.trash", []);
    answer("sources_trash", [{ path: "r", error: "read only" }]);
    havePlaces(place("cloud", "gdrive"));
    await actions.trash([]);
    await actions.trash([file("/a/x"), remote("r"), remote("ro", false)]);
    expect(sent("op:files.trash")).toEqual([{ paths: ["/a/x"] }]);
    expect(sent("sources_trash")).toEqual([{ id: "cloud", items: [{ path: "r", folder: false }] }]);
    expect(errors()).toEqual(["r couldn't be moved to the Google Drive trash: read only"]);
    expect(changed).toHaveBeenCalledTimes(1);
  });

  it("says what removing does where each item is", () => {
    havePlaces(place("cloud", "gdrive"), place("b", "s3"), place("o", "onedrive"));
    const at = (source: string) => sourceItem(source, stat("r"), true);
    const label = (...items: Parameters<typeof itemTrashWords>[0]) => itemTrashWords(items).label;
    expect(label(file("/a/x"))).toBe("Move to Trash");
    expect(label(at("cloud"))).toBe("Move to Google Drive trash");
    expect(label(at("o"))).toBe("Move to OneDrive trash");
    expect(label(at("cloud"), at("o"))).toBe("Move to trash");
    expect(label(at("b"))).toBe("Delete");
    expect(label(at("cloud"), at("b"))).toBe("Delete");
    expect(label(at("unknown"))).toBe("Delete");
    expect(itemTrashWords([at("b")]).verb).toBe("be deleted");
  });

  it("leaves everything as it was when the person says no in the system's question", async () => {
    havePlaces(place("cloud", "s3"));
    const { actions, store, selected } = setup(undefined, { next: () => "next" });
    refuse("sources_trash", "Nothing was deleted.");
    store.getState().select(["cloud:r"]);
    await actions.trash([remote("r")]);
    expect(sent("sources_trash")).toHaveLength(1);
    expect(ui.notify).not.toHaveBeenCalled();
    expect(selected()).toEqual(["cloud:r"]);
  });

  it("asks first where the Trash is closed to Misty, but not for storage", async () => {
    const { actions, api, selected, store } = setup(undefined, { next: () => "next" });
    api.trashReady.mockResolvedValue(false);
    store.getState().select(["/a/x"]);
    await actions.trash([file("/a/x")]);
    expect(sent("op:files.trash")).toEqual([]);
    expect(selected()).toEqual(["/a/x"]);
    answer("sources_trash", []);
    await actions.trash([remote("r")]);
    expect(api.trashReady).toHaveBeenCalledTimes(1);
    expect(sent("sources_trash")).toHaveLength(1);
  });

  it("asks before replacing files, since the replaced ones go to the Trash", async () => {
    const { actions, api } = setup();
    answer("op:files.conflicts", [{ source: "/b/x", existing: entry("/here/x") }]);
    api.conflicts.mockResolvedValue({ "/b/x": "replace" });
    api.trashReady.mockResolvedValue(false);
    await actions.transfer("copy", ["/b/x"], "/here");
    expect(api.trashReady).toHaveBeenCalledTimes(1);
    expect(sent("files_transfer")).toEqual([]);
  });

  it("deletes immediately only after asking", async () => {
    const { actions, api, run } = setup();
    answer("op:files.delete_now", { failed: [], cancelled: false });
    actions.deleteNow([file("/a/x"), file("/a/y")]);
    await flush();
    expect(api.confirm).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Delete 2 items immediately?" }),
    );
    expect(sent("op:files.delete_now")).toEqual([{ paths: ["/a/x", "/a/y"] }]);
    expect(run.mock.calls[0][2]).toMatchObject({ atOnce: true, noRetry: true });
    answer("op:files.delete_now", {
      failed: [{ path: "/a/x", error: "busy" }],
      cancelled: false,
    });
    actions.deleteNow([file("/a/x")]);
    await flush();
    expect(errors()).toEqual(["x couldn't be deleted: busy"]);
    api.confirm.mockClear();
    actions.deleteNow([remote("r")]);
    expect(api.confirm).not.toHaveBeenCalled();
  });

  it("closes the delete question at once, however long the delete takes", async () => {
    const { actions, api } = setup(undefined, {
      run: (() => new Promise(() => undefined)) as never,
    });
    let closed = false;
    api.confirm.mockImplementationOnce(async (options) => {
      await options.onConfirm?.();
      closed = true;
      return true;
    });
    actions.deleteNow([file("/a/x")]);
    await flush();
    expect(closed).toBe(true);
  });

  it("says that a stopped delete already deleted some of it", async () => {
    const { actions } = setup();
    answer("op:files.delete_now", { failed: [], cancelled: true });
    actions.deleteNow([file("/a/x")]);
    await flush();
    expect(errors()).toEqual(["Deleting stopped. What was already deleted is gone for good."]);
  });

  it("picks the next item once the picked ones are gone, but not over a newer pick", async () => {
    const { actions, store, selected } = setup(undefined, { next: () => "/here/c" });
    answer("op:files.trash", []);
    store.getState().select(["/here/b"]);
    await actions.trash([file("/here/b")]);
    expect(selected()).toEqual(["/here/c"]);
    store.getState().select(["/here/a"]);
    await actions.trash([file("/here/b")]);
    expect(selected()).toEqual(["/here/a"]);
    refuse("op:files.trash", "locked");
    await actions.trash([file("/here/a")]);
    expect(selected()).toEqual(["/here/a"]);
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

describe("the Trash", () => {
  const binned = (id: string, more: Partial<TrashedItem> = {}) =>
    trashedItem({
      id,
      name: id,
      originalPath: `/a/${id}`,
      trashedPath: `/T/${id}`,
      trashedAt: 0,
      kind: "file",
      size: 0,
      ...more,
    });
  const doubt = (id: string, why: "unknown" | "gone" | "taken") => ({
    id,
    name: id,
    folder: "/a",
    why,
  });

  it("asks before putting back what can't simply go back, and does as answered", async () => {
    const { actions, api } = setup({ kind: "trash" });
    const doubts = [doubt("t2", "taken"), doubt("t3", "unknown"), doubt("t4", "gone")];
    answer("op:files.put_back_doubts", doubts);
    answer("op:files.put_back", { created: [], failed: [], cancelled: false });
    picking.pickPaths.mockResolvedValueOnce(["/there"]);
    answer("op:files.conflicts", []);
    answer("files_transfer", { created: ["/there/t3"], failed: [], cancelled: false });
    api.putBack.mockResolvedValueOnce({ t2: "back", t3: "move", t4: "leave" });
    actions.putBack([binned("t1"), binned("t2"), binned("t3", { originalPath: "" }), binned("t4")]);
    await vi.waitFor(() => expect(sent("files_transfer")).toHaveLength(1));
    expect(api.putBack).toHaveBeenCalledWith(doubts);
    expect(sent("op:files.put_back")).toEqual([{ ids: ["t1", "t2"] }]);
    expect(sent("files_transfer")[0]).toMatchObject({
      op: "move",
      sources: ["/T/t3"],
      dir: "/there",
    });
  });

  it("puts nothing back when the person would rather not", async () => {
    const { actions, api } = setup({ kind: "trash" });
    answer("op:files.put_back_doubts", [doubt("t1", "taken")]);
    api.putBack.mockResolvedValueOnce(null);
    actions.putBack([binned("t1")]);
    await flush();
    expect(sent("op:files.put_back")).toEqual([]);
  });

  it("empties the Trash after saying how many items go", async () => {
    const { actions, api } = setup({ kind: "trash" });
    const held = [{ id: "t1" }, { id: "t2" }];
    answer("op:files.trashed", held);
    answer("op:files.delete_trashed", [{ path: "/T/t2", error: "locked" }]);
    api.confirm.mockResolvedValueOnce(false);
    actions.emptyTrash();
    await flush();
    expect(api.confirm).toHaveBeenCalledWith(
      expect.objectContaining({
        title: "Delete 2 items in the Trash?",
        what: expect.stringContaining("You can't undo this."),
      }),
    );
    expect(sent("op:files.delete_trashed")).toEqual([]);
    actions.emptyTrash();
    await vi.waitFor(() => expect(errors()).toHaveLength(1));
    expect(sent("op:files.delete_trashed")).toEqual([{ ids: ["t1", "t2"] }]);
  });

  it("doesn't ask when the Trash is empty", async () => {
    const { actions, api } = setup({ kind: "trash" });
    answer("op:files.trashed", []);
    actions.emptyTrash();
    await flush();
    expect(api.confirm).not.toHaveBeenCalled();
  });
});

describe("archives", () => {
  it("looks inside one instead of handing it to another app", async () => {
    const { actions, api, selected } = setup();
    answer("op:files.extract_some", "/here/x");
    actions.open(file("/here/x.zip"));
    expect(api.archive).toHaveBeenCalledWith("/here/x.zip", 1, expect.any(Function));
    expect(sent("files_open")).toEqual([]);
    api.archive.mock.calls[0][2](["a/b.txt"]);
    await vi.waitFor(() => expect(selected()).toEqual(["/here/x"]));
    expect(sent("op:files.extract_some")).toEqual([{ path: "/here/x.zip", items: ["a/b.txt"] }]);
    answer("op:files.extract", "/here/x 2");
    api.archive.mock.calls[0][2]();
    await vi.waitFor(() => expect(selected()).toEqual(["/here/x 2"]));
  });
});

describe("a new folder with what is picked", () => {
  it("moves everything into it as one operation", async () => {
    const { actions, asked, run, selected } = setup();
    refuse("op:files.info", "not there");
    answer("files_arrange", { created: [], failed: [], cancelled: false });
    actions.folderWith([file("/here/a"), file("/here/b")]);
    expect(asked.name?.title).toBe("New folder with 2 items");
    await asked.name?.onConfirm("Both");
    expect(sent("files_arrange")[0]).toMatchObject({
      plan: {
        moves: [
          { from: "/here/a", to: "/here/Both", name: "a", replace: false },
          { from: "/here/b", to: "/here/Both", name: "b", replace: false },
        ],
      },
    });
    expect(run).toHaveBeenCalledTimes(1);
    expect(selected()).toEqual(["/here/Both"]);
  });

  it("refuses a name that is taken or leads elsewhere", async () => {
    const { actions, asked } = setup();
    answer("op:files.info", { entry: entry("/here/Both") });
    actions.folderWith([file("/here/a")]);
    for (const name of ["Both", "../up", "a/b", "..", " "])
      await expect(asked.name?.onConfirm(name)).rejects.toThrow();
    expect(sent("files_arrange")).toEqual([]);
  });
});

describe("pasting what isn't a file", () => {
  it("makes a file from copied text or a picture", async () => {
    const { actions, selected } = setup();
    answer("files_clipboard", { paths: [], cut: false });
    answer("op:files.paste_new", "/here/Pasted text.txt");
    await actions.paste();
    expect(sent("op:files.paste_new")).toEqual([{ dir: "/here" }]);
    expect(selected()).toEqual(["/here/Pasted text.txt"]);
    refuse("op:files.paste_new", "There's nothing copied that can be pasted here.");
    await actions.paste();
    expect(errors()).toHaveLength(1);
  });
});

describe("dialogs it opens", () => {
  it("opens each tool's dialog with what it needs", async () => {
    const { actions, api, selected, changed } = setup();
    actions.batchRename([file("/a/x"), remote("r")]);
    expect(api.batchRename.mock.calls[0][0]).toEqual(["/a/x"]);
    api.batchRename.mock.calls[0][1](["/a/z"], []);
    expect(selected()).toEqual(["/a/z"]);
    expect(changed).toHaveBeenCalled();
    expect(errors()).toEqual([]);
    api.batchRename.mock.calls[0][1]([], [{ path: "/a/q", error: "locked" }]);
    expect(errors()).toEqual(["q couldn't be renamed: locked"]);
    actions.compare([dir("/a/x"), dir("/a/y")]);
    actions.compare([file("/a/x"), file("/a/y")]);
    actions.compare([file("/a/x")]);
    expect(api.compare.mock.calls).toEqual([["/a/x", "/a/y", changed]]);
    expect(api.compareText.mock.calls).toEqual([["/a/x", "/a/y", changed]]);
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
    expect(api.attributes.mock.calls).toEqual([["/a/x", changed]]);
    actions.addLocation();
    expect(api.addLocation).toHaveBeenCalled();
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
