import { describe, expect, it } from "vitest";
import type { FileEntry } from "@/features/file-access";
import { addedMsOf, tagsText } from "./date_added";
import { diskItem, sourceItem } from "@/features/file-manager/model";

const file = (more: Partial<FileEntry> & { addedMs?: number } = {}) =>
  diskItem({
    name: "a.txt",
    path: "/a.txt",
    kind: "file",
    size: 1,
    modifiedMs: 1,
    createdMs: 2,
    hidden: false,
    ...more,
  });

describe("what only some places know", () => {
  it("reads the date added, never the created one", () => {
    expect(addedMsOf(file({ addedMs: 5 }))).toBe(5);
    expect(addedMsOf(file())).toBeUndefined();
    expect(addedMsOf(file({ addedMs: 0 }))).toBeUndefined();
    const there = { path: "a", name: "a", folder: false, size: 1, modified: 1 };
    expect(addedMsOf(sourceItem("s", there, true))).toBeUndefined();
  });

  it("names an item's tags, or none", () => {
    const tags = [
      { name: "Red", color: 6 },
      { name: "Work", color: 0 },
    ];
    expect(tagsText(file({ tags }))).toBe("Red, Work");
    expect(tagsText(file())).toBeUndefined();
  });
});
