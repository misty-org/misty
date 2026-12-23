import { describe, expect, it } from "vitest";
import type { ArchiveItem } from "@/features/files";
import { archiveTree, folderAbove } from "./archive_tree";

const item = (path: string, kind: ArchiveItem["kind"] = "file"): ArchiveItem => ({
  path,
  kind,
  size: 1,
  locked: false,
});
const names = (tree: ReturnType<typeof archiveTree>, folder: string) =>
  tree.get(folder)?.map((row) => row.name);

describe("archiveTree", () => {
  it("makes the folders an archive doesn't list, and puts folders first", () => {
    const tree = archiveTree([item("b.txt"), item("a/deep/x10.txt"), item("a/deep/x9.txt")]);
    expect(names(tree, "")).toEqual(["a", "b.txt"]);
    expect(names(tree, "a")).toEqual(["deep"]);
    expect(names(tree, "a/deep")).toEqual(["x9.txt", "x10.txt"]);
  });

  it("keeps what a folder says of itself when it is listed after what it holds", () => {
    const tree = archiveTree([item("a/x.txt"), item("a", "folder"), item("empty", "folder")]);
    expect(tree.get("")?.[0]).toMatchObject({ path: "a", folder: true, item: { kind: "folder" } });
    expect(names(tree, "")).toEqual(["a", "empty"]);
    expect(names(tree, "empty")).toEqual([]);
  });

  it("opens what is listed as a file but holds others", () => {
    const tree = archiveTree([item("a"), item("a/x.txt")]);
    expect(tree.get("")).toHaveLength(1);
    expect(names(tree, "a")).toEqual(["x.txt"]);
  });

  it("has nothing in an empty archive", () => {
    expect(names(archiveTree([]), "")).toEqual([]);
    expect(folderAbove("a/b")).toBe("a");
    expect(folderAbove("a")).toBe("");
  });
});
