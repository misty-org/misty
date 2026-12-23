import { expect, it } from "vitest";
import { turnReviewFiles } from "./turn_review";
import type { Item } from "./turn_item_types";

const base = {
  id: "one",
  threadId: "thread",
  turnId: "turn",
  ordinal: 0,
  status: "completed",
} as const;
it("keeps per-file patch text and multiple captured edits in order without reading the live repository", () => {
  const path = "src/a.ts";
  const diff = "@@ -1 +1 @@\n-a\n+b\n";
  const items: Item[] = [
    { ...base, type: "file_change", path, changes: [{ kind: "update", path, diff }] },
    {
      ...base,
      type: "tool",
      name: "MultiEdit",
      pictures: [],
      input: {
        file_path: path,
        edits: [
          { old_string: "b", new_string: "c" },
          { old_string: "c", new_string: "d" },
        ],
      },
    },
    { ...base, type: "file_change", path, status: "failed", changes: [], diff: "do not show" },
    {
      ...base,
      type: "tool",
      name: "Read",
      pictures: [],
      input: { file_path: path, content: "not an edit" },
    },
  ];
  expect(turnReviewFiles([{ path }, { path: "missing.ts" }], items)).toEqual([
    {
      path,
      changes: [
        { path, patch: `--- a/${path}\n+++ b/${path}\n${diff}` },
        { path, before: "b", after: "c" },
        { path, before: "c", after: "d" },
      ],
    },
    { path: "missing.ts", changes: [] },
  ]);
});
