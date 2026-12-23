import { expect, it } from "vitest";
import { applyEdits, editBetween, folderOf, inFolder, nameOf } from "./workspace_files";

it("turns one text into another with a single small edit", () => {
  for (const [from, to] of [
    ["one\ntwo\nthree", "one\n2\nthree"],
    ["aaa", "aaaa"],
    ["abab", "ab"],
    ["", "new"],
    ["old", ""],
    ["same", "same"],
  ] as const)
    expect(applyEdits(from, editBetween(from, to))).toBe(to);
  expect(editBetween("same", "same")).toEqual([]);
  expect(editBetween("one two three", "one 2 three")).toEqual([{ at: 4, remove: 3, insert: "2" }]);
});

it("makes several edits, each placed in the text before any of them", () => {
  const edits = [
    { at: 0, remove: 1, insert: "A" },
    { at: 3, remove: 0, insert: "!" },
  ];
  expect(applyEdits("abc", edits)).toBe("Abc!");
});

it("refuses edits that don't fit the text", () => {
  for (const edits of [
    [{ at: 2, remove: 5, insert: "" }],
    [{ at: -1, remove: 0, insert: "x" }],
    [{ at: 0.5, remove: 0, insert: "x" }],
    [
      { at: 2, remove: 1, insert: "" },
      { at: 1, remove: 1, insert: "" },
    ],
  ])
    expect(() => applyEdits("abc", edits)).toThrow("don't fit");
});

it("joins and splits paths inside a workspace", () => {
  expect(inFolder("", "a.ts")).toBe("a.ts");
  expect(inFolder("src", "a.ts")).toBe("src/a.ts");
  expect(nameOf("src/lib/a.ts")).toBe("a.ts");
  expect(folderOf("src/lib/a.ts")).toBe("src/lib");
  expect(folderOf("a.ts")).toBe("");
});
