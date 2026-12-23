import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/files";
import { answer, flush, refuseThere, resetNative, sent } from "./tests/native";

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
const settings = vi.hoisted(() => ({ openSettings: vi.fn() }));
vi.mock("@/features/settings", () => settings);
vi.mock("@/features/account", () => ({ openSignInSheet: vi.fn() }));

import { enclosing, pathSegments, typedPath } from "./browser_parts";
import { dropClip } from "./computer_clip";
import { failedState } from "./computer_states";
import type { FilesDialogs, NameAsk } from "./dialogs/UseFilesDialogs";
import { canCreateIn, canPasteIn, createFileActions, createsFiles } from "./file_actions";
import { canDropIn } from "./file_drag";
import { createIn, listPlace } from "./list_folder";
import { computerItem, diskItem, placeInside, sourceItem, type FilesPlace } from "./model";
import { foldersThere, isPart, pathThere, sourceOf } from "./sources";
import { createBrowserStore } from "./store/browser_store";
import { refreshUnwatched, retainListing, useListingStore } from "./store/listing_cache";
import { readSavedTabs } from "./store/saved_tabs";
import { useIndexSearch } from "./use_listing";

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
const there = (path: string, more: Partial<FileEntry> = {}) =>
  computerItem("studio", entry(path, more));
const here = (path: string) => diskItem(entry(path));
const cloud = sourceItem(
  "cloud",
  { path: "c", name: "c", folder: false, size: 1, modified: 1 },
  true,
);
const studio = (path: string): Extract<FilesPlace, { kind: "computer" }> => ({
  kind: "computer",
  device: "studio",
  name: "Studio Mac",
  path,
});
const hello = {
  name: "Studio Mac",
  platform: "macos",
  home: "/Users/me",
  places: [
    { name: "me", path: "/Users/me", kind: "home" },
    { name: "Desktop", path: "/Users/me/Desktop", kind: "desktop" },
  ],
};

function setup(place: FilesPlace) {
  const store = createBrowserStore(place);
  const asked: { name?: NameAsk } = {};
  const api = {
    name: vi.fn((ask: NameAsk) => (asked.name = ask)),
    conflicts: vi.fn(async () => ({}) as Record<string, "replace"> | null),
  };
  const run = vi.fn(async (_label: string, work: (opId: string) => Promise<unknown>) =>
    work("op1"),
  );
  const actions = createFileActions({
    store,
    run: run as never,
    ask: () => api as unknown as FilesDialogs,
    changed: vi.fn(),
    next: () => undefined,
  });
  return { actions, store, api, asked, selected: () => [...store.getState().selected] };
}
const errors = () =>
  ui.notify.mock.calls.map(([notice]) => (notice as { message: string }).message);

beforeEach(() => {
  resetNative();
  dropClip();
  ui.notify.mockClear();
  answer("files_conflicts_on", []);
  answer("files_transfer_on", { created: [], failed: [], cancelled: false });
});

describe("a place on another computer", () => {
  it("starts from the folders that computer offers, which only open", async () => {
    answer("on:files.hello", hello);
    const items = await listPlace(studio(""), false);
    expect(sent("on:files.hello")).toEqual([{ device: "studio" }]);
    expect(items.map((item) => item.name)).toEqual(["me", "Desktop"]);
    expect(sourceOf(items[0])).toMatchObject({ canRename: false, canTrash: false });
    expect(placeInside(items[0], studio(""))).toEqual(studio("/Users/me"));
    expect(canDropIn(studio("/x"), items, true)).toBe(false);
  });

  it("lists a folder, and knows when it got only part of it", async () => {
    answer("on:files.list", { path: "/x", entries: [entry("/x/a")], truncated: true });
    const items = await listPlace(studio("/x"), true);
    expect(sent("on:files.list")).toEqual([{ device: "studio", path: "/x", hidden: true }]);
    expect(items[0].id).toBe("computer:studio:/x/a");
    expect(isPart(items)).toBe(true);
    answer("on:files.list", { path: "/x", entries: [], truncated: false });
    expect(isPart(await listPlace(studio("/x"), true))).toBe(false);
  });

  it("makes folders there and no files", async () => {
    answer("on:files.create_folder", entry("/x/new", { kind: "folder" }));
    await expect(createIn(studio("/x"), "folder", "new")).resolves.toBe("computer:studio:/x/new");
    await expect(createIn(studio("/x"), "file", "new")).rejects.toThrow(
      "Nothing can be made here.",
    );
    expect(createsFiles(studio("/x"))).toBe(false);
    expect([canCreateIn(studio("/x")), canPasteIn(studio("/x"))]).toEqual([true, true]);
    expect([canCreateIn(studio("")), canPasteIn(studio(""))]).toEqual([false, false]);
  });

  it("has a path of its own, up to the computer", async () => {
    const go = vi.fn();
    const segments = pathSegments(studio("/Users/me"), null, go);
    expect(segments.map((each) => each.label)).toEqual(["Studio Mac", "/", "Users", "me"]);
    segments[0].onSelect?.();
    expect(go).toHaveBeenCalledWith(studio(""));
    expect(typedPath(studio("/Users/me"))).toBe("/Users/me");
    expect(enclosing(studio("/Users/me"))).toEqual(studio("/Users"));
    expect(enclosing(studio("/"))).toEqual(studio(""));
    expect(enclosing(studio(""))).toBeUndefined();
    answer("on:files.hello", hello);
    await listPlace(studio(""), false);
    expect(foldersThere("studio", "", "/Users/me/Projects/a")).toEqual([
      "",
      "/Users/me",
      "/Users/me/Projects",
      "/Users/me/Projects/a",
    ]);
    await expect(pathThere("studio", "~/Projects")).resolves.toBe("/Users/me/Projects");
    await expect(pathThere("studio", "Projects")).resolves.toBeNull();
  });

  it("is kept with the tabs", () => {
    const side = (place: unknown) => ({
      sides: [{ places: [place], open: 0 }],
      active: 0,
      split: 50,
    });
    expect(readSavedTabs(side(studio("/x")))?.sides[0].places).toEqual([studio("/x")]);
    expect(readSavedTabs(side({ kind: "computer", name: "A", path: "/x" }))).toBeNull();
  });

  it("keeps the code of a listing that failed, and is read again after a change here", async () => {
    refuseThere("on:files.list", "device_waiting", "Say yes on Studio Mac to open its files here.");
    const release = retainListing(studio("/w"), false);
    const now = () => useListingStore.getState().entries["computer:studio:/w|shown"];
    await waitFor(() => expect(now()?.status).toBe("failed"));
    expect(now()).toMatchObject({
      code: "device_waiting",
      error: "Say yes on Studio Mac to open its files here.",
    });
    answer("on:files.list", { path: "/w", entries: [entry("/w/a")], truncated: false });
    refreshUnwatched();
    await waitFor(() => expect(now()?.items).toHaveLength(1));
    expect(now()?.code).toBeUndefined();
    release();
  });

  it("offers one thing to do for a code", () => {
    failedState("two_factor_required")?.action?.run();
    expect(settings.openSettings).toHaveBeenCalledWith("two-factor");
    expect(failedState("asleep")?.action).toBeUndefined();
    expect(failedState("constructor")).toBeUndefined();
    expect(failedState(undefined)).toBeUndefined();
  });
});

describe("copying and moving between computers", () => {
  it("asks about clashes first and selects what lands there", async () => {
    const { actions, api, selected } = setup(studio("/x"));
    answer("files_conflicts_on", [{ source: "/a/b", existing: entry("/x/b") }]);
    api.conflicts.mockResolvedValueOnce({ "/a/b": "replace" });
    answer("files_transfer_on", { created: ["/x/b"], failed: [], cancelled: false });
    await actions.drop([here("/a/b")], { dir: "/x", device: "studio" }, true);
    expect(sent("files_conflicts_on")).toEqual([
      { from: null, to: "studio", sources: ["/a/b"], dir: "/x" },
    ]);
    expect(sent("files_transfer_on")).toEqual([
      {
        op: "copy",
        from: null,
        to: "studio",
        sources: ["/a/b"],
        dir: "/x",
        resolutions: { "/a/b": "replace" },
        opId: "op1",
      },
    ]);
    expect(selected()).toEqual(["computer:studio:/x/b"]);
    api.conflicts.mockResolvedValueOnce(null);
    await actions.drop([here("/a/b")], { dir: "/x", device: "studio" }, true);
    expect(sent("files_transfer_on")).toHaveLength(1);
  });

  it("copies what is dragged here, and moves within that computer", async () => {
    const { actions } = setup({ kind: "disk", path: "/here" });
    actions.dropInto({ kind: "disk", path: "/here" }, [there("/x/a")], false);
    await flush();
    await flush();
    actions.dropInto(studio("/y"), [there("/x/a")], false);
    await flush();
    await flush();
    expect(sent("files_transfer_on")).toMatchObject([
      { op: "copy", from: "studio", to: null, dir: "/here" },
      { op: "move", from: "studio", to: "studio", dir: "/y" },
    ]);
    await actions.drop([here("/a/b")], { dir: "/x", device: "studio" }, false, "move");
    expect(sent("files_transfer_on").at(-1)).toMatchObject({ op: "move", to: "studio" });
    await actions.drop([there("/x/a")], { dir: "/x", device: "studio" }, false);
    expect(sent("files_transfer_on")).toHaveLength(3);
    expect(sent("files_transfer")).toEqual([]);
  });

  it("copies what is dragged to another drive, and moves it on ⌘", async () => {
    const { actions } = setup({ kind: "disk", path: "/here" });
    answer("op:files.conflicts", []);
    answer("files_transfer", { created: [], failed: [], cancelled: false });
    const into = { dir: "/Volumes/Stick/in" };
    await actions.drop([here("/a/x"), here("/Volumes/Stick/y")], into, false);
    await actions.drop([here("/a/x")], into, false, "move");
    await actions.drop([here("/a/x")], { dir: "/b" }, false);
    expect(sent("files_transfer")).toMatchObject([
      { op: "move", sources: ["/Volumes/Stick/y"] },
      { op: "copy", sources: ["/a/x"] },
      { op: "move", sources: ["/a/x"] },
      { op: "move", sources: ["/a/x"], dir: "/b" },
    ]);
  });

  it("says that cloud files go through this computer first", async () => {
    const { actions } = setup(studio("/x"));
    await actions.drop([cloud], { dir: "/x", device: "studio" }, true);
    expect(errors()[0]).toContain("Copy them to this computer first.");
    expect(sent("files_transfer_on")).toEqual([]);
    expect(canDropIn(studio("/x"), [cloud], true)).toBe(false);
    expect(canDropIn(studio("/x"), [here("/a")], true)).toBe(true);
    expect(canDropIn(studio("/x"), [there("/x/a")], false)).toBe(false);
    expect(canDropIn({ kind: "disk", path: "/x" }, [there("/x/a")], false)).toBe(true);
  });

  it("lets go of what was copied there once anything is copied here", async () => {
    answer("files_clipboard", { paths: [], cut: false, stamp: 1 });
    setup(studio("/x")).actions.clip([there("/x/a")], false);
    await flush();
    answer("files_clipboard", { paths: [], cut: false, stamp: 2 });
    await setup(studio("/y")).actions.paste();
    expect(sent("files_transfer_on")).toEqual([]);
    expect(sent("op:files.paste_new")).toEqual([]);
  });

  it("pastes what was copied there, until files are copied here", async () => {
    answer("files_clipboard", { paths: ["/old"], cut: false });
    const from = setup(studio("/x"));
    from.actions.clip([there("/x/a"), there("/x/b")], true);
    expect(sent("files_clipboard_set")).toEqual([]);
    const into = setup({ kind: "disk", path: "/here" });
    await into.actions.paste();
    expect(sent("files_transfer_on")).toMatchObject([
      { op: "move", from: "studio", to: null, sources: ["/x/a", "/x/b"], dir: "/here" },
    ]);

    from.actions.clip([there("/x/a")], false);
    await flush();
    answer("files_clipboard", { paths: ["/new"], cut: false });
    await setup(studio("/y")).actions.paste();
    expect(sent("files_transfer_on")[1]).toMatchObject({
      op: "copy",
      from: null,
      to: "studio",
      sources: ["/new"],
      dir: "/y",
    });
  });

  it("shows that computer's sentence when it can't", async () => {
    const { actions } = setup(studio("/x"));
    refuseThere("files_conflicts_on", "asleep", "Studio Mac is asleep or offline.");
    await actions.drop([here("/a")], { dir: "/x", device: "studio" }, true);
    expect(errors()).toEqual(["Studio Mac is asleep or offline."]);
  });
});

describe("changing files there", () => {
  it("renames, duplicates and moves to the Trash", async () => {
    const { actions, asked, selected } = setup(studio("/x"));
    answer("on:files.rename", entry("/x/b"));
    actions.rename(there("/x/a"));
    await asked.name?.onConfirm("b");
    expect(sent("on:files.rename")).toEqual([{ device: "studio", path: "/x/a", name: "b" }]);
    expect(selected()).toEqual(["computer:studio:/x/b"]);
    answer("on:files.duplicate", { created: ["/x/b copy"], failed: [] });
    actions.duplicate([there("/x/b")]);
    await flush();
    expect(selected()).toEqual(["computer:studio:/x/b copy"]);
    answer("on:files.trash", { trashed: [], failed: [] });
    await actions.trash([there("/x/a"), there("/x/b")]);
    expect(sent("on:files.trash")).toEqual([{ device: "studio", paths: ["/x/a", "/x/b"] }]);
    expect(errors()).toEqual([]);
    refuseThere("on:files.trash", "timeout", "Studio Mac didn't answer.");
    await actions.trash([there("/x/a")]);
    expect(errors()).toEqual(["Studio Mac didn't answer."]);
  });

  it("answers with the same result as the Trash here", async () => {
    const failed = [{ path: "/x/b", error: "It is locked." }];
    answer("on:files.trash", { trashed: [{ id: "1" }], failed });
    const items = [there("/x/a"), there("/x/b")];
    await expect(sourceOf(items[0]).trash?.(items)).resolves.toEqual({ failed, cancelled: false });
  });

  it("goes into folders and only looks at files", () => {
    const { actions, store } = setup(studio("/x"));
    const file = there("/x/a.pdf");
    actions.open(file);
    expect(store.getState().quick).toBe(file);
    expect(sent("files_open")).toEqual([]);
    actions.open(there("/x/d", { kind: "folder" }));
    expect(store.getState().place).toEqual(studio("/x/d"));
  });
});

describe("searching there", () => {
  const index = { state: "off", files: 0 } as const;

  it("asks that computer, and says when it may have more", async () => {
    answer("on:files.find", { items: [entry("/x/plan")], state: "indexing" });
    const { result } = renderHook(() => useIndexSearch(studio("/x"), " plan ", index));
    await waitFor(() => expect(result.current?.status).toBe("ready"));
    expect(sent("on:files.find")).toEqual([
      { device: "studio", query: "plan", path: "/x", limit: 500 },
    ]);
    expect(sent("files_search")).toEqual([]);
    expect(result.current).toMatchObject({
      partly: "Studio Mac is still being indexed, so there may be more.",
      items: [{ id: "computer:studio:/x/plan" }],
    });
  });

  it("says why it couldn't, and tries again", async () => {
    refuseThere("on:files.find", "app_closed", "Open Misty on Studio Mac.");
    const { result } = renderHook(() => useIndexSearch(studio(""), "plan", index));
    await waitFor(() => expect(result.current?.status).toBe("failed"));
    expect(result.current).toMatchObject({ message: "Open Misty on Studio Mac." });
    answer("on:files.find", { items: [], state: "ready" });
    act(() => {
      if (result.current?.status === "failed") result.current.retry();
    });
    await waitFor(() => expect(result.current?.status).toBe("ready"));
    expect(sent("on:files.find").at(-1)).toEqual({ device: "studio", query: "plan", limit: 500 });
  });
});
