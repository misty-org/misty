import { workspaceChanges } from "@misty-ui/desktop";
import { describe, expect, it } from "vitest";
import { mergeText, type Take } from "./textMerge";

const merged = (left: string, right: string, takes: (Take | undefined)[] = []) =>
  mergeText(right, workspaceChanges("a.txt", left, right), takes);
const all = (left: string, right: string, take: Take) =>
  merged(
    left,
    right,
    workspaceChanges("a.txt", left, right).map(() => take),
  );

const pairs: [string, string, string][] = [
  ["a changed line", "one\ntwo\nthree\n", "one\n2\nthree\n"],
  ["lines only on the left", "one\ntwo\nthree\n", "one\nthree\n"],
  ["lines only on the right", "one\nthree\n", "one\ntwo\nthree\n"],
  ["a change at each end", "a\nb\nc\nd\ne\n", "x\nb\nc\nd\ny\n"],
  ["no last line break on the left", "one\ntwo", "one\ntwo\nthree\n"],
  ["no last line break on the right", "one\ntwo\n", "one\n2"],
  ["an empty left", "", "one\ntwo\n"],
  ["an empty right", "one\ntwo\n", ""],
  ["nothing in common", "a\nb", "c\nd"],
  ["characters outside the basic plane", "one 🙂\ntwo\n", "one 🙃\ntwo\n"],
];

describe("mergeText", () => {
  it.each(pairs)("gives back either file whole, with %s", (_name, left, right) => {
    expect(all(left, right, "left")).toBe(left);
    expect(all(left, right, "right")).toBe(right);
  });

  it("takes the left where nothing was chosen", () => {
    expect(merged("a\nsame\nb\n", "x\nsame\ny\n", [undefined, "right"])).toBe("a\nsame\ny\n");
  });

  it("puts the left before the right when both are taken, on lines of their own", () => {
    expect(all("one\ntwo\nend\n", "one\n2\nend\n", "both")).toBe("one\ntwo\n2\nend\n");
    expect(all("one\ntwo", "one\n2", "both")).toBe("one\ntwo\n2");
  });
});
