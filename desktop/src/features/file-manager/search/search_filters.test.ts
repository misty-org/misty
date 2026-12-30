import { describe, expect, it } from "vitest";
import type { FileEntry } from "@/features/file-access";
import { diskItem } from "@/features/file-manager/model";
import { filtering, narrowOf, noFilters, passes, type FilesFilters } from "./search_filters";

const MB = 1024 * 1024;
const DAY = 24 * 60 * 60 * 1000;
const now = new Date(2026, 5, 15, 12).getTime();

const file = (name: string, more: Partial<FileEntry> = {}) =>
  diskItem({
    name,
    path: `/x/${name}`,
    kind: "file",
    size: 10,
    modifiedMs: now,
    createdMs: 0,
    hidden: false,
    ...more,
  });

const with_ = (change: Partial<FilesFilters>): FilesFilters => ({ ...noFilters, ...change });

describe("passes", () => {
  it("lets everything through with no filters", () => {
    expect(passes(file("a.bin"), noFilters, now)).toBe(true);
    expect(filtering(noFilters)).toBe(false);
  });

  it("keeps items of the chosen kind", () => {
    const folder = file("dir", { kind: "folder" });
    expect(passes(folder, with_({ kind: "folder" }), now)).toBe(true);
    expect(passes(file("a.txt"), with_({ kind: "folder" }), now)).toBe(false);
    expect(passes(folder, with_({ kind: "picture" }), now)).toBe(false);
    expect(passes(file("a.png"), with_({ kind: "picture" }), now)).toBe(true);
    expect(passes(file("a.mp4"), with_({ kind: "video" }), now)).toBe(true);
    expect(passes(file("a.mp3"), with_({ kind: "audio" }), now)).toBe(true);
    expect(passes(file("a.ts"), with_({ kind: "text" }), now)).toBe(true);
    expect(passes(file("a.pdf"), with_({ kind: "document" }), now)).toBe(true);
    expect(passes(file("a.docx"), with_({ kind: "document" }), now)).toBe(true);
    expect(passes(file("a.png"), with_({ kind: "document" }), now)).toBe(false);
    expect(filtering(with_({ kind: "video" }))).toBe(true);
  });

  it("keeps files in the chosen size band, never folders", () => {
    expect(passes(file("a", { size: MB - 1 }), with_({ size: "small" }), now)).toBe(true);
    expect(passes(file("a", { size: MB }), with_({ size: "small" }), now)).toBe(false);
    expect(passes(file("a", { size: 5 * MB }), with_({ size: "medium" }), now)).toBe(true);
    expect(passes(file("a", { size: 200 * MB }), with_({ size: "large" }), now)).toBe(true);
    expect(passes(file("a", { size: 2048 * MB }), with_({ size: "huge" }), now)).toBe(true);
    expect(passes(file("a", { size: 2 * MB }), with_({ size: "huge" }), now)).toBe(false);
    expect(passes(file("d", { kind: "folder" }), with_({ size: "small" }), now)).toBe(false);
  });

  it("keeps what changed within the chosen time", () => {
    const morning = new Date(2026, 5, 15, 1).getTime();
    const yesterday = new Date(2026, 5, 14, 23).getTime();
    expect(passes(file("a", { modifiedMs: morning }), with_({ modified: "today" }), now)).toBe(
      true,
    );
    expect(passes(file("a", { modifiedMs: yesterday }), with_({ modified: "today" }), now)).toBe(
      false,
    );
    expect(passes(file("a", { modifiedMs: now - 6 * DAY }), with_({ modified: "week" }), now)).toBe(
      true,
    );
    expect(
      passes(file("a", { modifiedMs: now - 20 * DAY }), with_({ modified: "week" }), now),
    ).toBe(false);
    expect(
      passes(file("a", { modifiedMs: now - 20 * DAY }), with_({ modified: "month" }), now),
    ).toBe(true);
    expect(
      passes(file("a", { modifiedMs: now - 400 * DAY }), with_({ modified: "year" }), now),
    ).toBe(false);
  });

  it("needs every chosen tag", () => {
    const tagged = file("a", {
      tags: [
        { name: "Red", color: 6 },
        { name: "Work", color: 0 },
      ],
    });
    expect(passes(tagged, with_({ tags: ["Red", "Work"] }), now)).toBe(true);
    expect(passes(tagged, with_({ tags: ["Red", "Home"] }), now)).toBe(false);
    expect(filtering(with_({ tags: ["Red"] }))).toBe(true);
  });
});

describe("narrowOf", () => {
  it("asks the index for nothing when nothing narrows", () => {
    expect(narrowOf(noFilters, now)).toBeUndefined();
  });

  it("turns filters into the index's narrowing", () => {
    expect(narrowOf(with_({ kind: "folder" }), now)).toEqual({ folders: true });
    expect(narrowOf(with_({ kind: "audio" }), now)?.extensions).toContain("flac");
    expect(narrowOf(with_({ size: "small" }), now)).toEqual({ sizeBelow: MB });
    expect(narrowOf(with_({ size: "medium" }), now)).toEqual({
      sizeAtLeast: MB,
      sizeBelow: 100 * MB,
    });
    expect(narrowOf(with_({ size: "large" }), now)).toEqual({
      sizeAtLeast: 100 * MB,
      sizeBelow: 1024 * MB,
    });
    expect(narrowOf(with_({ size: "huge" }), now)).toEqual({ sizeAtLeast: 1024 * MB });
    expect(narrowOf(with_({ modified: "today" }), now)).toEqual({
      modifiedAfter: new Date(2026, 5, 15).getTime(),
    });
    expect(narrowOf(with_({ modified: "week" }), now)).toEqual({ modifiedAfter: now - 7 * DAY });
    expect(narrowOf(with_({ modified: "month" }), now)).toEqual({ modifiedAfter: now - 30 * DAY });
    expect(narrowOf(with_({ modified: "year" }), now)).toEqual({ modifiedAfter: now - 365 * DAY });
  });
});
