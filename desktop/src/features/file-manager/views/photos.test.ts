import { beforeEach, expect, it, vi } from "vitest";
import { answer, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));

import { everyPhoto, photosIn } from "./photos";

const stat = (path: string) => ({ path, name: path, folder: false, size: 1, modified: 2 });

beforeEach(resetNative);

it("lists one place's photos, and every place's as the item each is", async () => {
  answer("sources_by_date", [stat("a.jpg")]);
  const one = await photosIn({ ...everyPhoto, source: "s" });
  expect(one.map((item) => item.id)).toEqual(["s:a.jpg"]);
  answer("sources_by_date", [
    {
      item: {
        kind: "disk",
        entry: { path: "/p/b.jpg", name: "b.jpg", kind: "file", size: 1, modifiedMs: 3 },
      },
      taken: 90,
    },
    { item: { kind: "source", source: "t", writable: true, stat: stat("c.jpg") }, taken: null },
  ]);
  const every = await photosIn(everyPhoto);
  expect(every.map((item) => [item.id, item.modifiedMs])).toEqual([
    ["/p/b.jpg", 90],
    ["t:c.jpg", 2],
  ]);
  // Each can still be changed where it is.
  expect(every[1].source).toMatchObject({ kind: "source", source: "t", writable: true });
  expect(sent("sources_by_date")).toEqual([{ id: "s" }, { id: "all" }]);
});
