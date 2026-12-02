import { renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/files";
import { diskItem } from "@/features/spaces/file-manager/model";
import { arrange, lowerName, useArranged } from "./arrange";
import { arrangeOrder, type ArrangeRow } from "./arrange_rules";

const item = (name: string, more: Partial<FileEntry> = {}) =>
  diskItem({
    name,
    path: `/x/${name}`,
    kind: "file",
    size: 1,
    modifiedMs: 1,
    createdMs: 0,
    hidden: false,
    ...more,
  });

const names = (items: { name: string }[]) => items.map((each) => each.name);

describe("arrange", () => {
  const items = [
    item("b.txt", { size: 30, modifiedMs: 3 }),
    item("Zeta", { kind: "folder", size: 999, modifiedMs: 1 }),
    item("a10.png", { size: 10, modifiedMs: 2 }),
    item("a2.png", { size: 20, modifiedMs: 4 }),
  ];

  it("leaves the order alone when nothing is asked", () => {
    expect(arrange(items, { needle: "", sort: undefined, finder: false })).toBe(items);
  });

  it("filters by the lowered needle", () => {
    expect(names(arrange(items, { needle: "a", sort: undefined, finder: false }))).toEqual([
      "Zeta",
      "a10.png",
      "a2.png",
    ]);
  });

  it("orders Finder style with folders first and numbers read as numbers", () => {
    expect(names(arrange(items, { needle: "", sort: undefined, finder: true }))).toEqual([
      "Zeta",
      "a2.png",
      "a10.png",
      "b.txt",
    ]);
  });

  it("sorts by each column, both ways, with folders' sizes last", () => {
    const by = (key: "name" | "modified" | "size" | "kind", descending = false) =>
      names(arrange(items, { needle: "", sort: { key, descending }, finder: true }));
    expect(by("name")).toEqual(["a2.png", "a10.png", "b.txt", "Zeta"]);
    expect(by("modified", true)).toEqual(["a2.png", "b.txt", "a10.png", "Zeta"]);
    expect(by("size")).toEqual(["a10.png", "a2.png", "b.txt", "Zeta"]);
    expect(by("size", true)).toEqual(["b.txt", "a2.png", "a10.png", "Zeta"]);
    expect(by("kind")[0]).toBe("Zeta");
  });

  it("keeps a missing value after present ones and ties in place", () => {
    const rows: ArrangeRow[] = [
      { name: "a", lower: "a", folder: false, size: undefined, modified: 1, kind: "" },
      { name: "b", lower: "b", folder: false, size: undefined, modified: 1, kind: "" },
      { name: "c", lower: "c", folder: false, size: 5, modified: 1, kind: "" },
    ];
    expect(
      arrangeOrder(rows, { needle: "", sort: { key: "size", descending: false }, finder: false }),
    ).toEqual([2, 0, 1]);
  });

  it("remembers each item's lowered name", () => {
    const one = item("MiXeD");
    expect(lowerName(one)).toBe("mixed");
    expect(lowerName(one)).toBe("mixed");
  });

  it("arranges small lists right away in the hook", () => {
    const { result } = renderHook(() =>
      useArranged(items, { needle: "", sort: { key: "name", descending: true }, finder: false }),
    );
    expect(names(result.current)).toEqual(["Zeta", "b.txt", "a10.png", "a2.png"]);
  });

  it("arranges long lists off the main thread and shows the result once it lands", async () => {
    class FakeWorker {
      onmessage: ((event: { data: unknown }) => void) | null = null;
      onerror: (() => void) | null = null;
      postMessage(data: { seq: number; rows: ArrangeRow[]; ask: never }) {
        setTimeout(() =>
          this.onmessage?.({ data: { seq: data.seq, order: arrangeOrder(data.rows, data.ask) } }),
        );
      }
      terminate() {}
    }
    vi.stubGlobal("Worker", FakeWorker);
    const many = Array.from({ length: 5000 }, (_, index) => item(`f${5000 - index}`));
    const { result } = renderHook(() =>
      useArranged(many, { needle: "", sort: { key: "name", descending: false }, finder: false }),
    );
    expect(result.current).toBe(many);
    await waitFor(() => expect(result.current[0].name).toBe("f1"));
    expect(result.current[4999].name).toBe("f5000");
    vi.unstubAllGlobals();
  });
});
