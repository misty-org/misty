import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/files";
import { answer, flush, resetNative, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@/features/agents", () => import("./tests/agents"));

import { enclosing, keyCommands, pathSegments, searchLocations, typedPath } from "./browser_parts";
import type { FileActions } from "./file_actions";
import { diskItem, sourceItem, type FileItem, type FilesPlace } from "./model";
import type { PaneAPI } from "./pane_context";
import { createBrowserStore } from "./store/browser_store";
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
const places = {
  home: "/Users/me",
  desktop: "/Users/me/Desktop",
  documents: undefined,
  downloads: "/Users/me/Downloads",
  drives: [{ name: "Backup", path: "/Volumes/Backup", removable: true }],
};

beforeEach(() => resetNative());

describe("path segments", () => {
  it("lists a disk path's folders, naming drives, and goes to each", () => {
    const go = vi.fn();
    const segments = pathSegments({ kind: "disk", path: "/Volumes/Backup/x" }, places, go);
    expect(segments.map((segment) => segment.label)).toEqual(["/", "Volumes", "Backup", "x"]);
    segments[2].onSelect?.();
    expect(go).toHaveBeenCalledWith({ kind: "disk", path: "/Volumes/Backup" });
  });

  it("lists a project's folders from its root", () => {
    const go = vi.fn();
    const segments = pathSegments({ kind: "project", root: "/p", path: "/p/src" }, null, go);
    expect(segments.map((segment) => segment.label)).toEqual(["p", "src"]);
    segments[0].onSelect?.();
    expect(go).toHaveBeenCalledWith({ kind: "project", root: "/p", path: "/p" });
  });

  it("lists a place's folders under its name", () => {
    const go = vi.fn();
    const place = {
      kind: "source",
      source: "s",
      name: "Cloud",
      path: "a/b",
      writable: true,
    } as const;
    const segments = pathSegments(place, null, go);
    expect(segments.map((segment) => segment.label)).toEqual(["Cloud", "a", "b"]);
    segments[0].onSelect?.();
    segments[1].onSelect?.();
    expect(go.mock.calls).toEqual([[{ ...place, path: "" }], [{ ...place, path: "a" }]]);
  });

  it("names tags and lists", () => {
    expect(pathSegments({ kind: "tag", name: "Red", color: 6 }, null, vi.fn())[0].label).toBe(
      "Red",
    );
    expect(pathSegments({ kind: "trash" }, null, vi.fn())[0].label).toBe("Trash");
    expect(pathSegments({ kind: "map" }, null, vi.fn())[0].label).toBe("Files");
  });
});

describe("other browser parts", () => {
  it("types the open folder's path", () => {
    expect(typedPath({ kind: "disk", path: "/a" })).toBe("/a");
    expect(typedPath({ kind: "recent" })).toBe("");
  });

  it("offers search places once granted", () => {
    expect(searchLocations(places, false)).toEqual([]);
    expect(searchLocations(places, true).map((location) => location.label)).toEqual([
      "Home",
      "Desktop",
      "Downloads",
      "Backup",
      "Recent",
      "Starred",
      "Trash",
    ]);
  });

  it("finds the folder around a place", () => {
    expect(enclosing({ kind: "disk", path: "/a/b" })).toEqual({ kind: "disk", path: "/a" });
    expect(enclosing({ kind: "disk", path: "/" })).toBeUndefined();
    expect(enclosing({ kind: "project", root: "/p", path: "/p" })).toBeUndefined();
    expect(enclosing({ kind: "project", root: "/p", path: "/p/a" })).toEqual({
      kind: "project",
      root: "/p",
      path: "/p",
    });
    expect(enclosing({ kind: "recent" })).toBeUndefined();
  });
});

function pane(items: FileItem[], place: FilesPlace = { kind: "disk", path: "/a" }, granted = true) {
  const store = createBrowserStore(place, true);
  const actions = new Proxy(
    {},
    {
      get: (target: Record<string, unknown>, name: string) => (target[name] ??= vi.fn()),
    },
  ) as unknown as FileActions & Record<string, ReturnType<typeof vi.fn>>;
  const shown = new Map(items.map((item) => [item.id, item]));
  const api: PaneAPI = {
    store,
    granted,
    actions,
    shown: { current: shown },
    order: { current: { ids: [], perRow: 1 } },
    searchRef: { current: null },
  };
  const extras = {
    setInfo: vi.fn(),
    setView: vi.fn(),
    toggleHidden: vi.fn(),
    focusSearch: vi.fn(),
  };
  return { api, store, actions, extras };
}

describe("keyCommands", () => {
  const x = diskItem(entry("/a/x.txt"));
  const y = diskItem(entry("/a/y.txt", { tags: [{ name: "Red", color: 6 }] }));
  const folder = diskItem(entry("/a/d", { kind: "folder" }));

  it("works on the one picked item", () => {
    const { api, store, actions, extras } = pane([x, y, folder]);
    store.getState().select(["/a/x.txt"]);
    const commands = keyCommands(api, extras);
    expect(commands.selected).toEqual(["/a/x.txt"]);
    expect(commands.order()).toEqual({ ids: ["/a/x.txt", "/a/y.txt", "/a/d"], perRow: 1 });
    commands.open();
    commands.rename?.();
    commands.duplicate?.();
    commands.copy?.();
    commands.cut?.();
    commands.paste?.();
    commands.copyPath();
    commands.reveal();
    commands.trash?.();
    commands.deleteNow?.();
    commands.newFolder?.();
    expect(actions.open).toHaveBeenCalledWith(x);
    expect(actions.rename).toHaveBeenCalledWith(x);
    expect(actions.duplicate).toHaveBeenCalledWith([x]);
    expect(vi.mocked(actions.clip).mock.calls).toEqual([
      [[x], false],
      [[x], true],
    ]);
    expect(actions.paste).toHaveBeenCalled();
    expect(actions.copyPath).toHaveBeenCalledWith([x]);
    expect(actions.reveal).toHaveBeenCalledWith(x);
    expect(actions.trash).toHaveBeenCalledWith([x]);
    expect(actions.deleteNow).toHaveBeenCalledWith([x]);
    expect(actions.create).toHaveBeenCalledWith("folder");
    commands.quickLook();
    expect(store.getState().quick).toBe(x);
    commands.info();
    expect(extras.setInfo.mock.calls[0][0](true)).toBe(false);
    commands.view("grid");
    expect(extras.setView).toHaveBeenCalledWith("grid");
    commands.search();
    commands.toggleHidden?.();
    expect(extras.focusSearch).toHaveBeenCalled();
    expect(extras.toggleHidden).toHaveBeenCalled();
    commands.clear();
    expect(store.getState().selected.size).toBe(0);
  });

  it("moves, selects all and selects by typing in the shown order", () => {
    const { api, store, extras } = pane([x, y, folder]);
    api.order.current = { ids: ["/a/d", "/a/x.txt", "/a/y.txt"], perRow: 1 };
    const commands = keyCommands(api, extras);
    commands.typeSelect("y");
    expect([...store.getState().selected]).toEqual(["/a/y.txt"]);
    commands.typeSelect("zzz");
    expect([...store.getState().selected]).toEqual(["/a/y.txt"]);
    commands.move(-1, false);
    expect([...store.getState().selected]).toEqual(["/a/x.txt"]);
    commands.selectAll();
    expect(store.getState().selected.size).toBe(3);
  });

  it("goes up, back, forward and to the fixed places", () => {
    usePlacesStore.setState({ places: { ...places, applications: undefined } });
    const { api, store, extras } = pane([], { kind: "disk", path: "/a/b" });
    const commands = keyCommands(api, extras);
    commands.up();
    expect(store.getState().place).toEqual({ kind: "disk", path: "/a" });
    commands.back();
    expect(store.getState().place).toEqual({ kind: "disk", path: "/a/b" });
    commands.forward();
    commands.goTo?.("downloads");
    expect(store.getState().place).toEqual({ kind: "disk", path: "/Users/me/Downloads" });
    expect(store.getState().columnRoot).toEqual({ kind: "disk", path: "/Users/me/Downloads" });
    commands.goTo?.("applications");
    expect(store.getState().place).toEqual({ kind: "disk", path: "/Users/me/Downloads" });
    commands.goToFolder?.();
    expect(store.getState().pathEdit).toBe(1);
  });

  it("toggles a tag on the picked items by its number", () => {
    usePlacesStore.setState({ tags: [{ name: "Red", color: 6 }] });
    const { api, store, actions, extras } = pane([x, y]);
    store.getState().select(["/a/x.txt", "/a/y.txt"]);
    const commands = keyCommands(api, extras);
    commands.tagKey?.(0);
    commands.tagKey?.(5);
    expect(actions.tag).toHaveBeenCalledWith([x, y], { name: "Red", color: 6 }, true);
    expect(actions.tag).toHaveBeenCalledTimes(1);
    store.getState().select(["/a/y.txt"]);
    keyCommands(api, extras).tagKey?.(0);
    expect(actions.tag).toHaveBeenLastCalledWith([y], { name: "Red", color: 6 }, false);
    usePlacesStore.setState({ tags: [] });
    keyCommands(api, extras).tagKey?.(1);
    expect(actions.tag).toHaveBeenCalledTimes(3);
  });

  it("offers less without the grant or a local pick", async () => {
    answer("op:files.undo", {});
    const remote = sourceItem(
      "s",
      { path: "r", name: "r", folder: false, size: 1, modified: 1 },
      false,
    );
    const { api, store, extras, actions } = pane([remote], { kind: "recent" }, false);
    store.getState().select(["s:r"]);
    const commands = keyCommands(api, extras);
    expect(commands.duplicate).toBeUndefined();
    expect(commands.cut).toBeUndefined();
    expect(commands.paste).toBeUndefined();
    expect(commands.trash).toBeUndefined();
    expect(commands.deleteNow).toBeUndefined();
    expect(commands.newFolder).toBeUndefined();
    expect(commands.undo).toBeUndefined();
    expect(commands.goTo).toBeUndefined();
    expect(commands.rename).toBeUndefined();
    commands.up();
    expect(store.getState().history).toHaveLength(1);
    const granted = pane([], { kind: "disk", path: "/a" });
    keyCommands(granted.api, granted.extras).undo?.();
    keyCommands(granted.api, granted.extras).redo?.();
    await flush();
    expect(sent("op:files.undo")).toHaveLength(1);
    expect(sent("op:files.redo")).toHaveLength(1);
    expect(actions.open).not.toHaveBeenCalled();
  });

  it("hands picked files to a picker on open", () => {
    const { api, store, extras } = pane([x, y, folder]);
    const onPick = vi.fn();
    api.pick = { accept: [], multiple: true, onPick };
    store.getState().select(["/a/x.txt", "/a/d"]);
    keyCommands(api, extras).open();
    expect(onPick).toHaveBeenCalledWith([x]);
    store.getState().select(["/a/d"]);
    keyCommands(api, extras).quickLook();
    expect(store.getState().quick).toBeNull();
  });
});
