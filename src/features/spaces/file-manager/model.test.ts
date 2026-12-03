import { describe, expect, it } from "vitest";
import type { FileEntry, SourceStat, TrashedItem } from "@/features/files";
import {
  countText,
  extensionOf,
  formatDate,
  isArchive,
  isPictured,
  kindOf,
  messageOf,
} from "./format";
import {
  albumRef,
  browsable,
  checkName,
  childOf,
  diskItem,
  finderOrder,
  foldersAbove,
  foldersBetween,
  itemShape,
  localPath,
  nameOf,
  parentOf,
  placeFolder,
  placeInside,
  placeKey,
  projectItem,
  samePlace,
  shownItem,
  sourceItem,
  trashedItem,
} from "./model";

const entry = (path: string, more: Partial<FileEntry> = {}): FileEntry => ({
  name: nameOf(path),
  path,
  kind: "file",
  size: 10,
  modifiedMs: 5,
  createdMs: 1,
  hidden: false,
  ...more,
});

const stat = (path: string, more: Partial<SourceStat> = {}): SourceStat => ({
  path,
  name: nameOf(path),
  folder: false,
  size: 3,
  modified: 7,
  ...more,
});

describe("paths", () => {
  it("reads names and parents on unix and windows paths", () => {
    expect(nameOf("/a/b/c.txt")).toBe("c.txt");
    expect(nameOf("/a/b/")).toBe("b");
    expect(nameOf("/")).toBe("/");
    expect(parentOf("/a/b/c.txt")).toBe("/a/b");
    expect(parentOf("/a")).toBe("/");
    expect(parentOf("/")).toBe("/");
    expect(parentOf("C:\\Users\\ana")).toBe("C:\\Users");
    expect(parentOf("C:\\Users")).toBe("C:\\");
    expect(parentOf("plain")).toBe("plain");
  });

  it("joins a child with the folder's own separator", () => {
    expect(childOf("/a", "b")).toBe("/a/b");
    expect(childOf("/", "b")).toBe("/b");
    expect(childOf("C:\\Users", "ana")).toBe("C:\\Users\\ana");
  });

  it("refuses names a folder can't hold", () => {
    expect(checkName("ok.txt")).toBe("ok.txt");
    expect(() => checkName("  ")).toThrow("Give it a name.");
    expect(() => checkName("..")).toThrow("can't be used");
    expect(() => checkName("a/b")).toThrow("slash");
  });

  it("lists the folders from a root down to a path", () => {
    expect(foldersBetween("/r", "/r")).toEqual(["/r"]);
    expect(foldersBetween("/r", "/r/a/b")).toEqual(["/r", "/r/a", "/r/a/b"]);
    expect(foldersBetween("/r", "/elsewhere")).toEqual(["/elsewhere"]);
    expect(foldersAbove("/a/b")).toEqual(["/", "/a", "/a/b"]);
  });
});

describe("places", () => {
  it("keys each kind of place", () => {
    expect(placeKey({ kind: "disk", path: "/a" })).toBe("disk:/a");
    expect(placeKey({ kind: "project", root: "/r", path: "/r/a" })).toBe("project:/r/a");
    expect(placeKey({ kind: "tag", name: "Red", color: 6 })).toBe("tag:Red");
    expect(placeKey({ kind: "album", id: "1", name: "Trip" })).toBe("album:1");
    expect(placeKey({ kind: "source", source: "s", name: "S", path: "x", writable: false })).toBe(
      "source:s:x",
    );
    expect(
      placeKey({
        kind: "source",
        source: "s",
        name: "S",
        path: "x",
        writable: false,
        photos: true,
      }),
    ).toBe("source:s:photos");
    expect(placeKey({ kind: "trash" })).toBe("trash");
    expect(samePlace({ kind: "recent" }, { kind: "recent" })).toBe(true);
    expect(samePlace({ kind: "disk", path: "/a" }, { kind: "disk", path: "/b" })).toBe(false);
  });

  it("says which places have a folder and can be browsed", () => {
    expect(placeFolder({ kind: "disk", path: "/a" })).toBe("/a");
    expect(placeFolder({ kind: "project", root: "/r", path: "/r/x" })).toBe("/r/x");
    expect(placeFolder({ kind: "starred" })).toBeUndefined();
    expect(browsable({ kind: "source", source: "s", name: "S", path: "", writable: true })).toBe(
      true,
    );
    expect(browsable({ kind: "map" })).toBe(false);
  });

  it("opens a folder item as the place inside it", () => {
    const folder = diskItem(entry("/a/f", { kind: "folder" }));
    expect(placeInside(folder, { kind: "recent" })).toEqual({ kind: "disk", path: "/a/f" });
    expect(placeInside(diskItem(entry("/a/x")), { kind: "recent" })).toBeUndefined();
    const inProject = projectItem("/r/a", {
      name: "sub",
      isDir: true,
      size: 0,
      mtimeMs: 0,
    } as never);
    expect(placeInside(inProject, { kind: "project", root: "/r", path: "/r/a" })).toEqual({
      kind: "project",
      root: "/r",
      path: "/r/a/sub",
    });
    expect(placeInside(inProject, { kind: "recent" })).toEqual({
      kind: "project",
      root: "/r/a/sub",
      path: "/r/a/sub",
    });
    const remote = sourceItem("s", stat("d", { folder: true }), true);
    const from = { kind: "source", source: "s", name: "Cloud", path: "", writable: true } as const;
    expect(placeInside(remote, from)).toEqual({ ...from, path: "d" });
    expect(placeInside(remote, { kind: "recent" })).toBeUndefined();
  });
});

describe("items", () => {
  it("builds items from each source", () => {
    const local = diskItem(
      entry("/a/.hidden", { hidden: true, tags: [{ name: "Red", color: 6 }] }),
    );
    expect(local).toMatchObject({ id: "/a/.hidden", hidden: true, tags: [{ name: "Red" }] });
    expect(localPath(local)).toBe("/a/.hidden");
    expect(albumRef(local)).toEqual({ kind: "disk", path: "/a/.hidden" });

    const project = projectItem("/p", { name: ".git", isDir: true, size: 0, mtimeMs: 9 } as never);
    expect(project).toMatchObject({ id: "/p/.git", folder: true, hidden: true, modifiedMs: 9 });
    expect(localPath(project)).toBe("/p/.git");
    expect(albumRef(project)).toBeUndefined();

    const remote = sourceItem("s", stat("x/y.png"), false);
    expect(remote.id).toBe("s:x/y.png");
    expect(localPath(remote)).toBeUndefined();
    expect(albumRef(remote)).toEqual({ kind: "place", source: "s", path: "x/y.png" });

    const trashed: TrashedItem = {
      id: "t1",
      name: "old",
      originalPath: "/a/old",
      trashedPath: "/T/old",
      trashedAt: 4,
      kind: "folder",
      size: 1,
    };
    const binned = trashedItem(trashed);
    expect(binned).toMatchObject({ id: "trash:t1", folder: false, modifiedMs: 4 });
    expect(itemShape(binned)).toBe("folder");
    expect(itemShape(trashedItem({ ...trashed, kind: "file" }))).toBe("file");
    expect(itemShape(diskItem(entry("/f", { kind: "folder" })))).toBe("folder");

    expect(shownItem({ kind: "disk", entry: entry("/z") }).id).toBe("/z");
    expect(shownItem({ kind: "source", source: "s", writable: true, stat: stat("q") }).id).toBe(
      "s:q",
    );
  });

  it("orders folders first, then names as Finder does", () => {
    const items = [
      diskItem(entry("/file10")),
      diskItem(entry("/file2")),
      diskItem(entry("/zeta", { kind: "folder" })),
    ];
    expect(items.sort(finderOrder).map((item) => item.name)).toEqual(["zeta", "file2", "file10"]);
  });
});

describe("format", () => {
  it("names the kind of each item", () => {
    expect(kindOf(diskItem(entry("/a.pdf")))).toBe("PDF document");
    expect(kindOf(diskItem(entry("/a.weird")))).toBe("WEIRD file");
    expect(kindOf(diskItem(entry("/README")))).toBe("Document");
    expect(kindOf(diskItem(entry("/l", { kind: "link" })))).toBe("Alias");
    expect(kindOf(diskItem(entry("/X.app", { kind: "package" })))).toBe("Application");
    expect(kindOf(diskItem(entry("/X.bundle", { kind: "package" })))).toBe("Package");
    expect(kindOf(diskItem(entry("/d", { kind: "folder" })))).toBe("Folder");
  });

  it("reads extensions, pictures and archives", () => {
    expect(extensionOf("a.TXT")).toBe("txt");
    expect(extensionOf(".bashrc")).toBe("");
    expect(extensionOf("trailing.")).toBe("");
    expect(isPictured("x.HEIC")).toBe(true);
    expect(isPictured("x.txt")).toBe(false);
    expect(isArchive("x.tar.gz")).toBe(true);
  });

  it("writes dates, counts and messages", () => {
    expect(formatDate(0)).toBe("—");
    expect(formatDate(Number.NaN)).toBe("—");
    expect(formatDate(Date.UTC(2026, 0, 2))).toMatch(/2026/);
    expect(countText(1)).toBe("1 item");
    expect(countText(3, "file")).toBe("3 files");
    expect(messageOf(new Error("boom"), "fallback")).toBe("boom");
    expect(messageOf("said", "fallback")).toBe("said");
    expect(messageOf({}, "fallback")).toBe("fallback");
    expect(messageOf(new Error("  "), "fallback")).toBe("fallback");
  });
});
