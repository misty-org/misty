import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry, SourceStat } from "@/features/file-access";
import { answer, emit, flush, refuse, resetNative, sent } from "./tests/native";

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
import { dragOut, carryFiles, canDropIn, draggedItems, takesDrop } from "./transfers/file_drag";
import { useFilesChoices } from "./settings/files_choices";
import { diskItem, sourceItem, trashedItem } from "./model";
import { createAlbum, useAlbums } from "./views/use_albums";
import { useDiskGrant } from "./settings/use_disk_grant";
import {
  refreshPlaces,
  useFreeSpace,
  useLoadPlaces,
  usePlacesStore,
} from "./sidebar/use_files_places";
import { useIndexSearch, useIndexStatus } from "./views/use_listing";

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
const stat = (path: string): SourceStat => ({
  path,
  name: path,
  folder: false,
  size: 1,
  modified: 1,
});

beforeEach(() => {
  resetNative();
  ui.notify.mockClear();
});

describe("useDiskGrant", () => {
  it("checks access, asks for it, and says when checking fails", async () => {
    answer("files_grant_status", "off");
    const { result } = renderHook(() => useDiskGrant());
    expect(result.current.grant.status).toBe("checking");
    await waitFor(() => expect(result.current.grant.status).toBe("off"));
    answer("files_grant", "on");
    act(() => result.current.ask());
    await waitFor(() => expect(result.current.grant.status).toBe("on"));
    expect(result.current.asking).toBe(false);
    answer("files_grant", "off");
    act(() => result.current.ask());
    await waitFor(() => expect(result.current.grant.status).toBe("off"));
    refuse("files_grant", "x");
    act(() => result.current.ask());
    await waitFor(() => expect(result.current.asking).toBe(false));
    expect(result.current.grant.status).toBe("off");
    expect(ui.notify).toHaveBeenCalledWith({ message: "x", tone: "error" });
    refuse("files_grant_status", "");
    act(() => result.current.check());
    await waitFor(() =>
      expect(result.current.grant).toEqual({
        status: "failed",
        message: "Misty couldn't check its access to your files.",
      }),
    );
  });

  it("closes every open page when access is turned off, and looks again on return", async () => {
    answer("files_grant_status", "system");
    const page = renderHook(() => useDiskGrant());
    const settings = renderHook(() => useDiskGrant());
    act(() => page.result.current.check());
    await waitFor(() => expect(page.result.current.grant.status).toBe("system"));
    answer("files_grant_status", "on");
    act(() => void window.dispatchEvent(new Event("focus")));
    await waitFor(() => expect(page.result.current.grant.status).toBe("on"));
    refuse("files_grant_status", "busy");
    act(() => void window.dispatchEvent(new Event("focus")));
    await act(flush);
    expect(page.result.current.grant.status).toBe("on");
    act(() => settings.result.current.revoke());
    await waitFor(() => expect(page.result.current.grant.status).toBe("off"));
    expect(sent("files_grant_revoke")).toHaveLength(1);
  });

  it("ignores a check that began before the person answered", async () => {
    answer("files_grant_status", "off");
    const { result } = renderHook(() => useDiskGrant());
    act(() => result.current.check());
    await waitFor(() => expect(result.current.grant.status).toBe("off"));
    let settle: (status: string) => void = () => undefined;
    answer("files_grant_status", () => new Promise((resolve) => (settle = resolve)));
    act(() => void window.dispatchEvent(new Event("focus")));
    answer("files_grant", "on");
    act(() => result.current.ask());
    await waitFor(() => expect(result.current.grant.status).toBe("on"));
    settle("off");
    await act(flush);
    expect(result.current.grant.status).toBe("on");
  });
});

describe("albums", () => {
  it("loads albums, follows changes, and adds or takes items", async () => {
    answer("albums_list", [{ id: "1", name: "Trip", count: 0, cover: null }]);
    useAlbums.getState().load();
    await waitFor(() => expect(useAlbums.getState().albums).toHaveLength(1));
    answer("albums_list", []);
    emit("sources://changed", null);
    await waitFor(() => expect(useAlbums.getState().albums).toEqual([]));
    refuse("albums_list", "x");
    useAlbums.getState().load();
    await flush();
    expect(useAlbums.getState().albums).toEqual([]);
    useAlbums.getState().startNew([{ kind: "disk", path: "/a" }]);
    expect(useAlbums.getState().naming).toEqual({ adding: [{ kind: "disk", path: "/a" }] });
    useAlbums.getState().stopNaming();
    expect(useAlbums.getState().naming).toBeNull();
    useAlbums.getState().add("1", []);
    useAlbums.getState().take("1", []);
    refuse("albums_add", "");
    refuse("albums_remove", "full");
    useAlbums.getState().add("1", [{ kind: "disk", path: "/a" }]);
    useAlbums.getState().take("1", [{ kind: "disk", path: "/a" }]);
    await flush();
    expect(ui.notify.mock.calls.map(([notice]) => (notice as { message: string }).message)).toEqual(
      ["Couldn't add to the album.", "full"],
    );
  });

  it("creates an album with its first items", async () => {
    answer("albums_create", "9");
    answer("albums_add", undefined);
    expect(await createAlbum(" New ", [{ kind: "disk", path: "/a" }])).toBe("9");
    expect(await createAlbum("Empty", [])).toBe("9");
    expect(sent("albums_create")).toEqual([{ name: "New" }, { name: "Empty" }]);
    expect(sent("albums_add")).toEqual([{ id: "9", items: [{ kind: "disk", path: "/a" }] }]);
  });
});

describe("places", () => {
  it("loads places, tags from everywhere and starred items", async () => {
    answer("files_places", { home: "/Users/me", drives: [] });
    answer("files_tags", [{ name: "Red", color: 6 }]);
    answer("sources_tag_names", [
      { name: "Red", color: 6 },
      { name: "Cloud", color: 2 },
    ]);
    answer("op:files.starred", [entry("/a/s")]);
    answer("sources_places", { sources: [], volumes: [] });
    renderHook(() => useLoadPlaces());
    await waitFor(() => expect(usePlacesStore.getState().places?.home).toBe("/Users/me"));
    await waitFor(() =>
      expect(usePlacesStore.getState().tags.map((tag) => tag.name)).toEqual(["Red", "Cloud"]),
    );
    expect([...usePlacesStore.getState().starred]).toEqual(["/a/s"]);
    expect(usePlacesStore.getState().sourcePlaces).toEqual({
      sources: [],
      volumes: [],
    });
    answer("sources_places", { sources: [], volumes: [{ name: "USB" }] });
    emit("sources://changed", null);
    await waitFor(() => expect(usePlacesStore.getState().sourcePlaces?.volumes).toHaveLength(1));
    refuse("sources_tag_names", "");
    answer("files_tags", [{ name: "Blue", color: 4 }]);
    refreshPlaces();
    await waitFor(() =>
      expect(usePlacesStore.getState().tags.map((tag) => tag.name)).toEqual(["Blue"]),
    );
  });

  it("lists the drives again on a refresh, a place change and when the window is back", async () => {
    answer("sources_places", { sources: [], volumes: [] });
    answer("files_tags", []);
    answer("sources_tag_names", []);
    answer("op:files.starred", []);
    const drives = () => usePlacesStore.getState().places?.drives.map((drive) => drive.name);
    const holding = (name: string) =>
      answer("files_places", { home: "/Users/me", drives: [{ name, path: `/Volumes/${name}` }] });
    holding("A");
    renderHook(() => useLoadPlaces());
    refreshPlaces();
    await waitFor(() => expect(drives()).toEqual(["A"]));
    holding("B");
    emit("sources://changed", null);
    await waitFor(() => expect(drives()).toEqual(["B"]));
    holding("C");
    window.dispatchEvent(new Event("focus"));
    await waitFor(() => expect(drives()).toEqual(["C"]));
  });

  it("reads the free space of the open folder", async () => {
    answer("op:files.free_space", { free: 5, total: 10 });
    const { result, rerender } = renderHook(({ folder }) => useFreeSpace(folder, 0), {
      initialProps: { folder: "/a" as string | undefined },
    });
    await waitFor(() => expect(result.current).toEqual({ free: 5, total: 10 }));
    rerender({ folder: undefined });
    await waitFor(() => expect(result.current).toBeNull());
    refuse("op:files.free_space", "x");
    rerender({ folder: "/b" });
    await flush();
    expect(result.current).toBeNull();
  });
});

describe("files choices", () => {
  it("remembers the view, hidden files, the inspector, zoom, folds and sort", () => {
    const { result } = renderHook(() => useFilesChoices());
    expect(result.current.view).toBe("list");
    act(() => result.current.setView("columns"));
    act(() => result.current.toggleHidden());
    act(() => result.current.setInfo((on) => !on));
    act(() => result.current.setZoom(2));
    act(() => result.current.setFolded("Tags", true));
    act(() => result.current.setFolded("Places", true));
    act(() => result.current.setFolded("Tags", false));
    act(() => result.current.setSort({ key: "size", descending: true }));
    expect(result.current).toMatchObject({
      view: "columns",
      hidden: true,
      info: false,
      zoom: 2,
      folded: ["Places"],
      sort: { key: "size", descending: true },
    });
    act(() => result.current.setInfo(true));
    expect(result.current.info).toBe(true);
  });
});

describe("dragging files", () => {
  it("remembers what is carried, even after the list under it changes", () => {
    const local = diskItem(entry("/a/x.txt"));
    carryFiles([local]);
    expect(draggedItems(["/a/x.txt", "other"], new Map())).toEqual([local]);
  });

  it("drags items out of the window, copying remote files first", async () => {
    answer("sources_open_copy", "/tmp/p");
    carryFiles([]);
    const trash = trashedItem({
      id: "t",
      name: "t",
      originalPath: "",
      trashedPath: "",
      trashedAt: 0,
      kind: "file",
      size: 0,
    });
    const shown = new Map([
      ["/a/x", diskItem(entry("/a/x"))],
      ["s:p", sourceItem("s", stat("p"), false)],
      ["trash:t", trash],
    ]);
    dragOut(["/a/x", "s:p", "trash:t"], shown);
    await flush();
    expect(sent("files_drag_out")).toEqual([{ paths: ["/a/x", "/tmp/p"] }]);
    refuse("files_drag_out", "");
    dragOut(["/a/x"], shown);
    await flush();
    await flush();
    expect(ui.notify).toHaveBeenCalledWith({
      message: "These couldn't be dragged out.",
      tone: "error",
    });
  });

  it("only drops into folders where it changes something", () => {
    const here = { kind: "disk", path: "/a" } as const;
    const items = [diskItem(entry("/a/x"))];
    expect(takesDrop(here)).toBe(true);
    expect(takesDrop({ kind: "recent" })).toBe(false);
    expect(canDropIn(here, items, false)).toBe(false);
    expect(canDropIn(here, items, true)).toBe(true);
    expect(canDropIn({ kind: "disk", path: "/b" }, items, false)).toBe(true);
    expect(canDropIn(here, [], true)).toBe(false);
  });
});

describe("search", () => {
  it("follows the index's status", async () => {
    answer("files_index_status", { state: "indexing", files: 3 });
    const { result, unmount } = renderHook(() => useIndexStatus());
    await waitFor(() => expect(result.current).toEqual({ state: "indexing", files: 3 }));
    emit("files://index", { state: "ready", files: 9 });
    await waitFor(() => expect(result.current.state).toBe("ready"));
    unmount();
  });

  it("joins name and content matches in a folder", async () => {
    answer("files_search", [entry("/a/notes.md"), entry("/a/plan.md")]);
    answer("sources_search", [
      { item: { kind: "disk", entry: entry("/a/plan.md") }, snippet: "the plan", score: 1 },
      {
        item: { kind: "source", source: "s", writable: false, stat: stat("deep.txt") },
        snippet: "deep",
        score: 1,
      },
    ]);
    const ready = { state: "ready" as const, files: 1 };
    const { result } = renderHook(() =>
      useIndexSearch({ kind: "disk", path: "/a" }, " plan ", ready, false),
    );
    expect(result.current).toEqual({ status: "loading" });
    await waitFor(() => expect(result.current?.status).toBe("ready"), { timeout: 2000 });
    const found = result.current?.status === "ready" ? result.current.items : [];
    expect(found.map((item) => [item.id, item.found?.snippet])).toEqual([
      ["/a/notes.md", undefined],
      ["/a/plan.md", "the plan"],
      ["s:deep.txt", "deep"],
    ]);
    expect(sent("files_search")[0]).toEqual({
      query: "plan",
      scope: "/a",
      limit: 500,
      narrow: null,
    });
    expect(sent("sources_search")[0]).toMatchObject({ folder: "/a" });
  });

  it("searches everywhere, or inside one place, and says when it fails", async () => {
    answer("files_search", []);
    answer("sources_search", []);
    const ready = { state: "ready" as const, files: 1 };
    const everywhere = renderHook(() =>
      useIndexSearch({ kind: "recent" }, "x", ready, true, { folders: true }),
    );
    await waitFor(() => expect(everywhere.result.current?.status).toBe("ready"));
    expect(sent("files_search")[0]).toEqual({
      query: "x",
      scope: null,
      limit: 500,
      narrow: { folders: true },
    });
    const place = { kind: "source", source: "s", name: "S", path: "d", writable: false } as const;
    const inPlace = renderHook(() => useIndexSearch(place, "y", { state: "off", files: 0 }));
    await waitFor(() => expect(inPlace.result.current?.status).toBe("ready"));
    expect(sent("sources_search").at(-1)).toMatchObject({ source: "s", path: "d" });
    refuse("files_search", "index broke");
    const failing = renderHook(() => useIndexSearch({ kind: "disk", path: "/a" }, "z", ready));
    await waitFor(() =>
      expect(failing.result.current).toMatchObject({ status: "failed", message: "index broke" }),
    );
    answer("files_search", [entry("/a/z")]);
    act(() => {
      if (failing.result.current?.status === "failed") failing.result.current.retry();
    });
    await waitFor(() => expect(failing.result.current?.status).toBe("ready"));
    const idle = renderHook(() => useIndexSearch({ kind: "disk", path: "/a" }, "  ", ready));
    expect(idle.result.current).toBeNull();
  });

  it("searches this computer's names once its index is ready", async () => {
    answer("files_search", [entry("/a/late.txt")]);
    answer("sources_search", []);
    const { result, rerender } = renderHook(
      ({ state }) => useIndexSearch({ kind: "recent" }, "late", { state, files: 0 }, true),
      { initialProps: { state: "indexing" as "indexing" | "ready" } },
    );
    await waitFor(() => expect(result.current?.status).toBe("ready"));
    expect(sent("files_search")).toHaveLength(0);
    rerender({ state: "ready" });
    await waitFor(() =>
      expect(result.current).toMatchObject({ status: "ready", items: [{ id: "/a/late.txt" }] }),
    );
  });
});
