import { expect, it } from "vitest";
import { detectFileTrigger, withFileReference } from "./file_references";

const typed = (text: string) => detectFileTrigger(text, text.length);

it("finds the file being typed", () => {
  expect(typed("Look at @src/ap")).toEqual({ query: "src/ap", start: 8, end: 15 });
  expect(typed('Look at @"My not')).toEqual({ query: "My not", start: 8, end: 16 });
  expect(typed("@")).toEqual({ query: "", start: 0, end: 1 });
  expect(typed("me@misty")).toBeNull();
  expect(typed("Look at @src/app.ts and")).toBeNull();
  expect(detectFileTrigger("@src/app.ts", 4)).toBeNull();
});

it("writes the reference in its place", () => {
  expect(withFileReference("See @ap now", { query: "ap", start: 4, end: 7 }, "src/app.ts")).toBe(
    "See @src/app.ts now",
  );
  expect(withFileReference("@re", typed("@re")!, "README.md")).toBe('@"README.md" ');
  expect(withFileReference("@no", typed("@no")!, "docs/My notes.md")).toBe('@"docs/My notes.md" ');
});
