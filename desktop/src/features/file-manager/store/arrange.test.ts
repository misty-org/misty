import { renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { FileEntry } from "@/features/file-access";
import { diskItem } from "@/features/file-manager/model";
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
      useArranged(
        items,
        { needle: "", sort: { key: "name", descending: true }, finder: false },
        "x",
      ),
    );
    expect(result.current.ready).toBe(true);
    expect(names(result.current.items)).toEqual(["Zeta", "b.txt", "a10.png", "a2.png"]);
  });

  it("shows a long list only once it is arranged, and keeps it while a newer one is", async () => {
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
    const many = Array.from({ length: 5002 }, (_, index) => item(`f${5002 - index}`));
    const ask = { needle: "", sort: { key: "name", descending: false }, finder: false } as const;
    const { result, rerender } = renderHook(
      ({ items, needle, scope }) => useArranged(items, { ...ask, needle }, scope),
      { initialProps: { items: many, needle: "", scope: "a" } },
    );
    expect(result.current).toEqual({ items: [], ready: false });
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current.items[0].name).toBe("f1");
    expect(result.current.items[5001].name).toBe("f5002");

    const fewer = many.filter((each) => each.name !== "f1");
    rerender({ items: fewer, needle: "f5002", scope: "a" });
    expect(result.current.ready).toBe(true);
    expect(result.current.items).toHaveLength(5001);
    expect(result.current.items[0].name).toBe("f2");
    await waitFor(() => expect(names(result.current.items)).toEqual(["f5002"]));

    rerender({ items: [...many], needle: "", scope: "b" });
    expect(result.current).toEqual({ items: [], ready: false });
    await waitFor(() => expect(result.current.items).toHaveLength(5002));
    vi.unstubAllGlobals();
  });
});
