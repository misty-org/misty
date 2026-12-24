import { describe, expect, it } from "vitest";
import { applyTextEdits } from "./lsp_text_edits";
import { replacementsIn, wholeTextEdit } from "./project_replace";

const at = (line: number, column: number) => ({ path: "a.ts", line, column, text: "" });
const replaced = (
  text: string,
  ...rest: [
    Parameters<typeof replacementsIn>[1],
    string,
    string,
    Parameters<typeof replacementsIn>[4],
  ]
) => applyTextEdits(text, replacementsIn(text, ...rest));

describe("replacing what a search found", () => {
  it("replaces every match on the found lines and leaves the others", () => {
    expect(replaced("a.b a.b\na.b\nAxB", [at(1, 1)], "a.b", "$1", {})).toBe("$1 $1\na.b\nAxB");
  });
  it("takes whole words, also next to letters outside English", () => {
    expect(replaced("cat café cat", [at(1, 1)], "cat", "dog", { wholeWord: true })).toBe(
      "dog café dog",
    );
    expect(() => replacementsIn("café", [at(1, 1)], "caf", "x", { wholeWord: true })).toThrow(
      "changed since",
    );
  });
  it("fills in what an expression found", () => {
    expect(
      replaced("get(one)", [at(1, 1)], "get\\((\\w+)\\)", "read($1, $$, $&)", { regex: true }),
    ).toBe("read(one, $, get(one))");
  });
  it("refuses a line that says something else now", () => {
    expect(() => replacementsIn("  one", [at(1, 1)], "one", "two", {})).toThrow("changed since");
    expect(() => replacementsIn("one", [at(4, 1)], "one", "two", {})).toThrow("changed since");
    expect(() => replacementsIn("one", [at(1, 1)], "(?i)one", "two", { regex: true })).toThrow(
      "not replaced here",
    );
  });
  it("can be taken back", () => {
    const { seen, edits } = wholeTextEdit("a.ts", "two\nlines", "one\n");
    expect(applyTextEdits(seen!, edits)).toBe("one\n");
  });
});
