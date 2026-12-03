import { Editor } from "@tiptap/core";
import { StarterKit } from "@tiptap/starter-kit";
import { afterEach, describe, expect, it, vi } from "vitest";

const tokenize = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/highlight/shiki_highlighter", () => ({ tokenize }));

import { NoteCodeBlock } from "./note_code_block";

const editors: Editor[] = [];

function editorWith(language: string | null, code: string) {
  const element = document.createElement("div");
  document.body.append(element);
  const editor = new Editor({
    element,
    extensions: [StarterKit.configure({ codeBlock: false }), NoteCodeBlock],
    content: {
      type: "doc",
      content: [
        {
          type: "codeBlock",
          attrs: { language },
          content: code ? [{ type: "text", text: code }] : [],
        },
      ],
    },
  });
  editors.push(editor);
  return { editor, element };
}

const colored = (element: HTMLElement) =>
  [...element.querySelectorAll<HTMLElement>("span[style]")].map((span) => [
    span.textContent,
    span.style.color,
  ]);

afterEach(() => {
  for (const editor of editors.splice(0)) {
    editor.view.dom.parentElement?.remove();
    editor.destroy();
  }
  tokenize.mockReset();
});

describe("NoteCodeBlock", () => {
  it("colors a known language's code once its tokens arrive", async () => {
    tokenize.mockResolvedValue([
      [
        { content: "const", color: "rgb(255, 0, 0)" },
        { content: " x", color: "" },
      ],
      [{ content: "y", color: "rgb(0, 0, 255)" }],
    ]);
    const { element } = editorWith("typescript", "const x\ny");
    await vi.waitFor(() =>
      expect(colored(element)).toEqual([
        ["const", "rgb(255, 0, 0)"],
        ["y", "rgb(0, 0, 255)"],
      ]),
    );
    expect(tokenize).toHaveBeenCalledWith("const x\ny", "typescript");
  });

  it("asks once for the same code and reuses what it learned in another editor", async () => {
    tokenize.mockResolvedValue([[{ content: "let", color: "rgb(1, 2, 3)" }]]);
    const first = editorWith("javascript", "let");
    await vi.waitFor(() => expect(colored(first.element)).toEqual([["let", "rgb(1, 2, 3)"]]));
    const second = editorWith("javascript", "let");
    expect(colored(second.element)).toEqual([["let", "rgb(1, 2, 3)"]]);
    expect(tokenize).toHaveBeenCalledTimes(1);
  });

  it("leaves code plain when highlighting fails or the language is unknown", async () => {
    tokenize.mockRejectedValue(new Error("no grammar"));
    const { element, editor } = editorWith("python", "print(1)");
    await vi.waitFor(() => expect(tokenize).toHaveBeenCalledTimes(1));
    editor.commands.insertContentAt(editor.state.doc.content.size, { type: "paragraph" });
    expect(colored(element)).toEqual([]);

    const plain = editorWith("not-a-language", "words");
    const none = editorWith(null, "words");
    expect(colored(plain.element)).toEqual([]);
    expect(colored(none.element)).toEqual([]);
    expect(tokenize).toHaveBeenCalledTimes(1);
  });

  it("highlights code again as it is typed, and stops once the editor closes", async () => {
    tokenize.mockImplementation(async (code: string) => [
      [{ content: code, color: "rgb(9, 9, 9)" }],
    ]);
    const { editor, element } = editorWith("rust", "fn");
    await vi.waitFor(() => expect(colored(element)).toEqual([["fn", "rgb(9, 9, 9)"]]));
    editor.commands.insertContentAt(3, " main");
    await vi.waitFor(() => expect(colored(element)).toEqual([["fn main", "rgb(9, 9, 9)"]]));
    editor.commands.insertContentAt(3, "!");
    editor.destroy();
    editors.splice(editors.indexOf(editor), 1);
    await vi.waitFor(() => expect(tokenize).toHaveBeenCalledTimes(3));
  });

  it("forgets the oldest highlighted code past its limit", async () => {
    tokenize.mockImplementation(async (code: string) => [
      [{ content: code, color: "rgb(4, 4, 4)" }],
    ]);
    for (let index = 0; index < 66; index += 1) {
      const { element } = editorWith("go", `v${index}`);
      await vi.waitFor(() => expect(colored(element)).toHaveLength(1));
    }
    const asked = tokenize.mock.calls.length;
    editorWith("go", "v0");
    await vi.waitFor(() => expect(tokenize.mock.calls.length).toBe(asked + 1));
  });
});
