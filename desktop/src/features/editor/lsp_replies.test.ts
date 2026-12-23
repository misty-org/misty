import { describe, expect, it } from "vitest";
import { safeDocsHtml } from "./lsp_docs_html";
import { readFileEdits, readPlaces } from "./lsp_replies";
import { applyTextEdits, StaleEditError } from "./lsp_text_edits";
import { lineChanges } from "./three_way_merge";

const range = (line: number, from: number, to: number, last = line) => ({
  start: { line, character: from },
  end: { line: last, character: to },
});

describe("applying a server's edits", () => {
  it("takes them in any order, and several at one place", () => {
    expect(
      applyTextEdits("ab\ncd\n", [
        { range: range(1, 0, 1), newText: "C" },
        { range: range(0, 0, 0), newText: "1" },
        { range: range(0, 0, 0), newText: "2" },
        { range: range(2, 0, 0), newText: "end\r\n" },
      ]),
    ).toBe("12ab\nCd\nend\n");
  });

  it("counts wide characters like servers do", () => {
    expect(applyTextEdits("'😀' x", [{ range: range(0, 5, 6), newText: "y" }])).toBe("'😀' y");
  });

  it("refuses edits that don't fit the text", () => {
    const edits = [{ range: range(0, 0, 3), newText: "new" }];
    expect(() => applyTextEdits("one", edits, "old")).toThrow(StaleEditError);
    expect(applyTextEdits("old", edits, "old")).toBe("new");
    expect(() => applyTextEdits("one", [{ range: range(4, 0, 1), newText: "" }])).toThrow();
    expect(() =>
      applyTextEdits("one", [...edits, { range: range(0, 1, 2), newText: "" }]),
    ).toThrow();
  });

  it("changes only the lines that differ", () => {
    const before = "a\nb\nc\nd\n";
    const after = "a\nB\nc\nd\ne\n";
    const changes = lineChanges(before, after);
    expect(changes).toEqual([
      { from: 2, to: 4, insert: "B\n" },
      { from: 8, to: 8, insert: "e\n" },
    ]);
  });
});

describe("reading a server's answers", () => {
  it("finds places in links and locations once each", () => {
    const places = readPlaces("/w", [
      { uri: "file:///w/b.ts", range: range(4, 2, 3) },
      {
        targetUri: "file:///w/a.ts",
        targetSelectionRange: range(0, 0, 1),
        targetRange: range(0, 0, 9),
      },
      { uri: "file:///w/b.ts", range: range(4, 2, 3) },
      { uri: "file:///usr/lib.d.ts", range: range(1, 0, 1) },
    ]);
    expect(places.map((it) => [it.relative, it.line, it.column])).toEqual([
      ["a.ts", 1, 1],
      ["b.ts", 5, 3],
      [null, 2, 1],
    ]);
    expect(readPlaces("/w", null)).toEqual([]);
  });

  it("makes all of a change or none of it", () => {
    const edit = { range: range(0, 0, 1), newText: "x" };
    expect(readFileEdits("/w", { changes: { "file:///w/a.ts": [edit] } })).toEqual([
      { relative: "a.ts", edits: [edit] },
    ]);
    expect(() => readFileEdits("/w", { changes: { "file:///x/a.ts": [edit] } })).toThrow(/outside/);
    expect(() =>
      readFileEdits("/w", {
        documentChanges: [{ kind: "rename", oldUri: "file:///w/a", newUri: "file:///w/b" }],
      }),
    ).toThrow(/file list/);
  });

  it("shows a library's docs without anything that runs or loads", () => {
    const html = safeDocsHtml(
      '<p onclick="x()">Hi <a href="https://e.com">there</a><img src=x onerror=x()></p>' +
        '<script>x()</script><pre><code class="ts">a</code></pre>',
    );
    expect(html).toBe('<p>Hi there</p><pre><code class="ts">a</code></pre>');
  });
});
