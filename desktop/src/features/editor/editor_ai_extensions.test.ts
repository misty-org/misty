import { basicSetup } from "@uiw/codemirror-extensions-basic-setup";
import { indentWithTab } from "@codemirror/commands";
import { EditorView, keymap, runScopeHandlers } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));

import {
  createEditorAiKeymap,
  createOpenRouterAutocompleteExtension,
  runOpenRouterInlineEdit,
  stripCodeFence,
  suggestionFrom,
} from "./editor_ai_extensions";
import { DEFAULT_EDITOR_AI_SETTINGS } from "./editor_ai_settings";

const settings = { ...DEFAULT_EDITOR_AI_SETTINGS, autocompleteEnabled: true };
let view: EditorView | undefined;

function editor(doc: string, extension: ConstructorParameters<typeof EditorView>[0] = {}) {
  view = new EditorView({
    ...extension,
    doc,
    parent: document.body,
    selection: { anchor: doc.length },
  });
  view.focus();
  return view;
}

const press = (at: EditorView, key: string, modifiers: KeyboardEventInit = {}) =>
  runScopeHandlers(at, new KeyboardEvent("keydown", { key, ...modifiers }), "editor");

const type = (at: EditorView, insert: string) => {
  const from = at.state.selection.main.head;
  at.dispatch({ changes: { from, insert }, selection: { anchor: from + insert.length } });
};

const reply = (text: string, truncated = false) =>
  invoke.mockImplementation(async (command: string) =>
    command === "editor_openrouter_complete" ? { text, model: "m", truncated } : undefined,
  );

beforeEach(() => {
  vi.useFakeTimers();
  invoke.mockReset();
});
afterEach(() => {
  view?.destroy();
  view = undefined;
  vi.useRealTimers();
});

describe("suggestions", () => {
  // The order the file editor uses: its own keys first, ours after.
  const suggesting = (doc: string) =>
    editor(doc, {
      extensions: [
        keymap.of([indentWithTab]),
        basicSetup(),
        createOpenRouterAutocompleteExtension({
          filePath: "a.ts",
          workspaceRoot: "/work",
          hasKey: true,
          settings,
        }),
      ],
    });

  it("takes a suggestion with Tab, and indents when there is none", async () => {
    reply("\n  return 1;\n");
    const at = suggesting("function one() ");
    type(at, "{");
    await vi.advanceTimersByTimeAsync(600);
    expect(at.dom.querySelector(".cm-inline-suggestion")).not.toBeNull();
    press(at, "Tab");
    expect(at.state.doc.toString()).toBe("function one() {\n  return 1;\n");
    press(at, "Tab");
    expect(at.state.doc.toString()).toBe("function one() {\n  return 1;\n  ");
  });

  it("drops a suggestion with Escape", async () => {
    reply("1;");
    const at = suggesting("const a =");
    type(at, " ");
    await vi.advanceTimersByTimeAsync(600);
    press(at, "Escape");
    expect(at.dom.querySelector(".cm-inline-suggestion")).toBeNull();
    expect(at.state.doc.toString()).toBe("const a = ");
  });

  it.each([
    ["typing", (at: EditorView) => type(at, "x")],
    ["moving", (at: EditorView) => at.dispatch({ selection: { anchor: 0 } })],
    ["closing the file", (at: EditorView) => at.destroy()],
  ])("closes the request after %s", async (_name, act) => {
    invoke.mockImplementation((command: string) =>
      command === "editor_openrouter_complete" ? new Promise(() => {}) : Promise.resolve(),
    );
    const at = suggesting("const a =");
    type(at, " ");
    await vi.advanceTimersByTimeAsync(600);
    const { requestId } = invoke.mock.calls[0]![1].request;
    act(at);
    expect(invoke).toHaveBeenLastCalledWith("editor_openrouter_cancel", { requestId });
  });

  it("asks for nothing when the file changes without focus", async () => {
    const at = suggesting("const a =");
    at.contentDOM.blur();
    at.dispatch({ changes: { from: 0, to: at.state.doc.length, insert: "const b = 2" } });
    await vi.advanceTimersByTimeAsync(600);
    expect(invoke).not.toHaveBeenCalled();
  });
});

it("uses its own keys ahead of the editor's", () => {
  const edit = vi.fn();
  const ask = vi.fn();
  const at = editor("one\ntwo", { extensions: [basicSetup(), createEditorAiKeymap(edit, ask)] });
  const mod = /Mac/.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true };
  const before = at.state.selection;
  press(at, "i", mod);
  press(at, "L", { ...mod, shiftKey: true, keyCode: 76 });
  expect([edit, ask].map((it) => it.mock.calls.length)).toEqual([1, 1]);
  expect(at.state.selection.eq(before)).toBe(true);
});

it("leaves the code in a reply as it is", () => {
  expect(stripCodeFence("  x = 1\n")).toBe("  x = 1\n");
  expect(stripCodeFence("```ts\n  x = 1\n```\n")).toBe("  x = 1");
  expect(stripCodeFence("a\n```\nb\n```")).toBe("a\n```\nb\n```");
  expect(suggestionFrom("one\ntwo\nthr", true)).toBe("one\ntwo");
  expect(suggestionFrom("one", true)).toBe("one");
  expect(suggestionFrom(" \n", false)).toBe("");
});

describe("inline edit", () => {
  const edit = (selection: string) =>
    runOpenRouterInlineEdit({
      filePath: "a.ts",
      workspaceRoot: "/work",
      instruction: "rename",
      selection,
      codeBefore: "",
      codeAfter: "",
      hasKey: true,
      settings,
    });

  it("keeps the indentation and the line break of the selection", async () => {
    reply("```ts\n  let b;\n```");
    expect(await edit("  let a;\n")).toBe("  let b;\n");
    reply("  let b;\n");
    expect(await edit("  let a;")).toBe("  let b;");
  });

  it("refuses an empty reply and one that was cut short", async () => {
    reply("```\n\n```");
    await expect(edit("let a;")).rejects.toThrow(/sent back nothing/);
    reply("let", true);
    await expect(edit("let a;")).rejects.toThrow(/cut short/);
  });
});
