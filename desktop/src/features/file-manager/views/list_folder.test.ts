import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileEntry, SourceStat } from "@/features/file-access";
import { answer, refuse, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));

import { createIn, finderOrdered, listPlace } from "./list_folder";
import { diskItem, sourceItem, trashedItem } from "@/features/file-manager/model";
import { bySource, failuresOf, sourceOf } from "@/features/file-manager/sources";
import { diskSource } from "@/features/file-manager/sources/disk_source";
import {
  cloudSource,
  openRemote,
  remoteSource,
} from "@/features/file-manager/sources/remote_source";
import { headOf } from "@/features/file-manager/sources/source_types";
import { trashSource } from "@/features/file-manager/sources/trash_source";

const entry = (path: string, more: Partial<FileEntry> = {}): FileEntry => ({
  name: path.split("/").pop() ?? path,
  path,
  kind: "file",
  size: 1,
  modifiedMs: 2,
  createdMs: 0,
  hidden: false,
  ...more,
});
const stat = (path: string, more: Partial<SourceStat> = {}): SourceStat => ({
  path,
  name: path.split("/").pop() ?? path,
  folder: false,
  size: 4,
  modified: 9,
  ...more,
});
const ids = (items: { id: string }[]) => items.map((item) => item.id);
const trashed = {
  id: "t1",
  name: "old",
  originalPath: "/a/old",
  trashedPath: "/T/old",
  trashedAt: 1,
  kind: "file" as const,
  size: 1,
};

beforeEach(resetNative);

describe("listPlace", () => {
  it("lists a disk folder without hidden files unless asked", async () => {
    answer("op:files.list", {
      path: "/a",
      entries: [entry("/a/x"), entry("/a/.git", { hidden: true })],
    });
    expect(ids(await listPlace({ kind: "disk", path: "/a" }, false))).toEqual(["/a/x"]);
    expect(ids(await listPlace({ kind: "disk", path: "/a" }, true))).toEqual(["/a/x", "/a/.git"]);
    expect(sent("op:files.list")[0]).toEqual({ path: "/a", hidden: false });
  });

  it("lists recent, starred, collections, the trash, albums and the map", async () => {
    answer("op:files.recent", [entry("/r")]);
    answer("op:files.starred", [entry("/s")]);
    answer("op:files.collection", (input: Record<string, unknown>) => [entry(`/${input.kind}`)]);
    answer("op:files.trashed", [trashed]);
    answer("albums_items", [{ kind: "source", source: "s", writable: false, stat: stat("p") }]);
    answer("photos_on_map", [
      { item: { kind: "disk", entry: entry("/m") }, latitude: 1, longitude: 2, taken: null },
    ]);
    expect(ids(await listPlace({ kind: "recent" }, false))).toEqual(["/r"]);
    expect(ids(await listPlace({ kind: "starred" }, false))).toEqual(["/s"]);
    expect(ids(await listPlace({ kind: "screenshots" }, false))).toEqual(["/screenshots"]);
    expect(ids(await listPlace({ kind: "videos" }, false))).toEqual(["/videos"]);
    expect(ids(await listPlace({ kind: "trash" }, false))).toEqual(["trash:t1"]);
    expect(ids(await listPlace({ kind: "album", id: "1", name: "A" }, false))).toEqual(["s:p"]);
    expect(ids(await listPlace({ kind: "map" }, false))).toEqual(["/m"]);
  });

  it("lists a tag from this computer and other places, even if the places fail", async () => {
    answer("op:files.tagged", [entry("/t")]);
    answer("sources_tagged", [{ ...stat("q"), source: "s", writable: true }]);
    expect(ids(await listPlace({ kind: "tag", name: "Red", color: 6 }, false))).toEqual([
      "/t",
      "s:q",
    ]);
    refuse("sources_tagged", "offline");
    expect(ids(await listPlace({ kind: "tag", name: "Red", color: 6 }, false))).toEqual(["/t"]);
  });

  it("lists a place's folder or its photos by date", async () => {
    answer("sources_list_dir", [stat("d/a"), stat("d/.b")]);
    answer("sources_by_date", [stat("p1"), stat("p2")]);
    const place = { kind: "source", source: "s", name: "S", path: "d", writable: true } as const;
    expect(ids(await listPlace(place, false))).toEqual(["s:d/a"]);
    expect(ids(await listPlace({ ...place, photos: true }, false))).toEqual(["s:p1", "s:p2"]);
    expect(sent("sources_list_dir")).toEqual([{ id: "s", path: "d" }]);
  });

  it("knows which places keep Finder's order", () => {
    expect(finderOrdered({ kind: "disk", path: "/" })).toBe(true);
    expect(
      finderOrdered({
        kind: "source",
        source: "s",
        name: "S",
        path: "",
        writable: true,
        photos: true,
      }),
    ).toBe(false);
    expect(finderOrdered({ kind: "recent" })).toBe(false);
  });
});

describe("createIn", () => {
  it("makes folders and files where it can", async () => {
    answer("op:files.create_folder", (input: Record<string, unknown>) =>
      entry(`${input.dir}/${input.name}`),
    );
    answer("op:files.create_file", (input: Record<string, unknown>) =>
      entry(`${input.dir}/${input.name}`),
    );
    answer("sources_create", (args: Record<string, unknown>) =>
      stat(`${args.folder}/${args.name}`),
    );
    expect(await createIn({ kind: "disk", path: "/a" }, "folder", "new")).toBe("/a/new");
    expect(
      await createIn(
        { kind: "source", source: "s", name: "S", path: "f", writable: true },
        "file",
        "n.txt",
      ),
    ).toBe("s:f/n.txt");
  });

  it("refuses places nothing can be made in, and bad names", async () => {
    await expect(createIn({ kind: "recent" }, "file", "x")).rejects.toThrow(
      "Nothing can be made here.",
    );
    await expect(createIn({ kind: "disk", path: "/a" }, "file", "a/b")).rejects.toThrow("slash");
  });
});

describe("source adapters", () => {
  it("picks the adapter for each item and groups items by it", () => {
    const local = diskItem(entry("/a"));
    const readOnly = sourceItem("s", stat("p"), false);
    const writable = sourceItem("s", stat("q"), true);
    expect(sourceOf(local)).toBe(diskSource);
    expect(sourceOf(readOnly)).toBe(remoteSource);
    expect(sourceOf(writable)).toBe(cloudSource);
    expect(sourceOf(trashedItem(trashed))).toBe(trashSource);
    const groups = bySource([local, writable, diskItem(entry("/b"))]);
    expect(groups.map(([adapter, items]) => [adapter.kind, ids(items)])).toEqual([
      ["disk", ["/a", "/b"]],
      ["source", ["s:q"]],
    ]);
  });

  it("renames, trashes, reveals and reads files on disk", async () => {
    const item = diskItem(entry("/a/x.txt", { modifiedMs: 3 }));
    answer("op:files.rename", entry("/a/y.txt"));
    answer("op:files.read_head", { text: "hi", truncated: false, binary: false });
    expect(await diskSource.rename?.(item, "y.txt")).toBe("/a/y.txt");
    expect(await diskSource.trash?.([item])).toEqual({ failed: [], cancelled: false });
    await diskSource.reveal?.(item);
    expect(await diskSource.readHead?.(item, 5)).toEqual({
      text: "hi",
      truncated: false,
      binary: false,
    });
    expect(diskSource.previewUrl(item)).toContain("/a/x.txt");
    expect(sent("op:files.trash")).toEqual([{ paths: ["/a/x.txt"] }]);
    expect(sent("files_reveal")).toEqual([{ path: "/a/x.txt" }]);
  });

  it("reads, renames and trashes in other places", async () => {
    const item = sourceItem("s", stat("d/a.txt", { etag: "e1" }), true);
    answer("sources_read", new TextEncoder().encode("hello!").buffer);
    answer("sources_rename", "d/b.txt");
    answer("sources_trash", [{ path: "d/a.txt", error: "locked" }, null, { path: 3, error: "x" }]);
    answer("sources_open_copy", "/tmp/copy");
    expect(await cloudSource.readHead?.({ ...item, size: 6 }, 5)).toEqual({
      text: "hello",
      truncated: true,
      binary: false,
    });
    expect(sent("sources_read")).toEqual([{ id: "s", path: "d/a.txt", offset: 0, length: 6 }]);
    expect(await cloudSource.rename?.(item, "b.txt")).toBe("s:d/b.txt");
    expect(await cloudSource.trash?.([item])).toEqual({
      failed: [
        { path: "d/a.txt", error: "locked" },
        { path: "", error: "x" },
      ],
      cancelled: false,
    });
    const picked = { path: "d/a.txt", folder: false };
    expect(sent("sources_rename")).toEqual([{ id: "s", ...picked, name: "b.txt" }]);
    expect(sent("sources_trash")).toEqual([{ id: "s", items: [picked] }]);
    expect(await openRemote(item)).toBe("/tmp/copy");
    expect(cloudSource.previewUrl(item)).toContain("v=e1");
    expect(remoteSource.previewUrl(diskItem(entry("/x")))).toBeUndefined();
    const local = diskItem(entry("/x"));
    await expect(cloudSource.rename?.(local, "y")).rejects.toThrow("can't be renamed");
    await expect(cloudSource.readHead?.(local, 1)).rejects.toThrow("isn't in a place");
    await expect(openRemote(local)).rejects.toThrow("isn't in a place");
  });

  it("puts back and purges from the Trash", async () => {
    const item = trashedItem(trashed);
    answer("op:files.put_back", {
      created: [],
      failed: [{ path: "/a/old", error: "x" }],
      cancelled: false,
    });
    answer("op:files.delete_trashed", []);
    expect(await trashSource.restore?.([item, diskItem(entry("/no"))])).toEqual([
      { path: "/a/old", error: "x" },
    ]);
    expect(await trashSource.purge?.([item])).toEqual([]);
    expect(sent("op:files.put_back")).toEqual([{ ids: ["t1"] }]);
    expect(trashSource.previewUrl(item)).toBeUndefined();
  });

  it("reads failures and file heads defensively", () => {
    expect(failuresOf("nope")).toEqual([]);
    expect(headOf(new Uint8Array([104, 0, 105]).buffer, 3, 10)).toEqual({
      text: "h\0i",
      truncated: false,
      binary: true,
    });
  });
});
