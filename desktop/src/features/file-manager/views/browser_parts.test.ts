import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/file-access";
import { resetNative } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));

import { enclosing, keyCommands, pathSegments, searchLocations, typedPath } from "./browser_parts";
import type { FileActions } from "@/features/file-manager/file_actions";
import {
  diskItem,
  sourceItem,
  type FileItem,
  type FilesPlace,
} from "@/features/file-manager/model";
import type { PaneAPI } from "@/features/file-manager/pane_context";
import { createBrowserStore } from "@/features/file-manager/store/browser_store";
import { createTabsStore } from "@/features/file-manager/store/tabs_store";
import { usePlacesStore } from "@/features/file-manager/sidebar/use_files_places";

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

  it("offers search places once they are known", () => {
    expect(searchLocations(null)).toEqual([]);
    expect(searchLocations(places).map((location) => location.label)).toEqual([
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
    expect(enclosing({ kind: "recent" })).toBeUndefined();
    const drive = { kind: "source", source: "g", name: "Drive", writable: true } as const;
    expect(enclosing({ ...drive, path: "a/b" })).toEqual({ ...drive, path: "a" });
    expect(enclosing({ ...drive, path: "a" })).toEqual({ ...drive, path: "" });
    expect(enclosing({ ...drive, path: "" })).toBeUndefined();
  });
});

function pane(items: FileItem[], place: FilesPlace = { kind: "disk", path: "/a" }) {
  const store = createBrowserStore(place);
  const actions = new Proxy(
    {},
    {
      get: (target: Record<string, unknown>, name: string) => (target[name] ??= vi.fn()),
    },
  ) as unknown as FileActions & Record<string, ReturnType<typeof vi.fn>>;
  const shown = new Map(items.map((item) => [item.id, item]));
  const api: PaneAPI = {
    store,
    actions,
    shown: { current: shown },
    order: { current: { ids: [], perRow: 1 } },
    searchRef: { current: null },
    changed: vi.fn(),
    area: { current: null },
    scroll: new Map(),
  };
  const extras = {
    tabs: createTabsStore({ start: place, saved: null, makePane: () => api }),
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

  it("opens every picked file", () => {
    const { api, store, actions, extras } = pane([x, y, folder]);
    store.getState().select(["/a/x.txt", "/a/y.txt"]);
    keyCommands(api, extras).open();
    expect(actions.openFiles).toHaveBeenCalledWith([x, y]);
  });

  it("doesn't Quick Look a folder", () => {
    const { api, store, extras } = pane([x, folder]);
    store.getState().select(["/a/d"]);
    keyCommands(api, extras).quickLook();
    expect(store.getState().quick).toBeNull();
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

  it("works on the other pane only while two are open", () => {
    const { api, store, extras } = pane([x]);
    store.getState().select(["/a/x.txt"]);
    const alone = keyCommands(api, extras);
    expect([alone.nextPane, alone.copyToOther, alone.moveToOther]).toEqual([
      undefined,
      undefined,
      undefined,
    ]);
    alone.twoPanes?.();
    expect(extras.tabs.getState().sides).toHaveLength(2);
    const [left, right] = extras.tabs.getState().sides;
    const paired = keyCommands(api, extras);
    expect(paired.copyToOther).toBeTypeOf("function");
    expect(extras.tabs.getState().active).toBe(right.id);
    expect(paired.nextPane).toBeUndefined();
    extras.tabs.getState().activate(left.id);
    keyCommands(api, extras).nextPane?.();
    expect(extras.tabs.getState().active).toBe(right.id);
    store.getState().select([]);
    expect(keyCommands(api, extras).copyToOther).toBeUndefined();
  });

  it("offers less without a local pick, and undoes anywhere", () => {
    const remote = sourceItem(
      "s",
      { path: "r", name: "r", folder: false, size: 1, modified: 1 },
      false,
    );
    const { api, store, extras, actions } = pane([remote], { kind: "recent" });
    store.getState().select(["s:r"]);
    const commands = keyCommands(api, extras);
    expect(commands.duplicate).toBeUndefined();
    expect(commands.cut).toBeUndefined();
    expect(commands.paste).toBeUndefined();
    expect(commands.trash).toBeUndefined();
    expect(commands.deleteNow).toBeUndefined();
    expect(commands.newFolder).toBeUndefined();
    expect(commands.rename).toBeUndefined();
    commands.up();
    expect(store.getState().history).toHaveLength(1);
    commands.undo?.();
    commands.redo?.();
    expect(actions.undo).toHaveBeenCalledTimes(1);
    expect(actions.redo).toHaveBeenCalledTimes(1);
    expect(actions.open).not.toHaveBeenCalled();
  });
});
