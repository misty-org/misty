import { useState } from "react";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { EditorView } from "@codemirror/view";
import type { EditorSymbols } from "./symbols/symbol_query";
import { FileEditor } from "./EditorPane";

const app = vi.hoisted(() => ({
  save: vi.fn(),
  beginReview: vi.fn(),
  searchWorkspace: vi.fn(),
  wrap: vi.fn(),
  markdown: vi.fn(),
  claim: vi.fn(),
  focusLine: vi.fn(),
  remove: vi.fn(),
  chatSave: vi.fn(),
  chatDirty: vi.fn(),
  cursor: vi.fn(),
  navigate: vi.fn(),
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewFocused: () => true,
  useWorkspaceViewId: () => "pane",
  useSpaceWindowStore: () => "space",
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ useAgentAccountId: () => "person" }));
vi.mock("@/features/agents/context-panel/files/files_store", () => ({
  fileName: (file: string) => file.split("/").pop(),
  useFilesStore: (pick: (input: unknown) => unknown) =>
    pick({ saveFile: app.chatSave, setFileDirty: app.chatDirty }),
}));
vi.mock("@/features/agents/context-panel/project_api", () => ({ errorText: String }));
vi.mock("@/shared/lib/editor_syntax", () => ({ usePluginSyntax: () => null }));
vi.mock("./plugin_syntax", () => ({ editorSyntax: () => [] }));
vi.mock("./HtmlPreview", () => ({ HtmlPreview: () => null }));
vi.mock("./FilePreviewPane", () => ({ FilePreviewPane: () => null }));
vi.mock("./MarkdownPreview", () => ({ MarkdownPreview: () => null }));
vi.mock("./editor_settings", () => ({ useEditorWordWrap: () => false }));
vi.mock("./focused_line", () => ({
  useFocusedLine: { setState: app.focusLine, getState: () => ({}) },
}));
vi.mock("@/features/shortcuts", () => ({ claimShortcuts: app.claim }));

const originalText = "red blue red\ngreen\nend";
function Harness({
  readOnly = false,
  jump = 0,
  symbols,
  initial = originalText,
  relative = "src/sample.txt",
  privateBuffer = false,
}: {
  readOnly?: boolean;
  jump?: number;
  symbols?: EditorSymbols;
  initial?: string;
  relative?: string;
  privateBuffer?: boolean;
}) {
  const [text, setText] = useState(initial);
  const [shown, onShow] = useState(false);
  return (
    <FileEditor
      path={"/approved/" + relative}
      wordWrap={false}
      onToggleWordWrap={app.wrap}
      content={{
        kind: "text",
        text: initial,
        size: initial.length,
        truncated: readOnly,
        mtimeMs: 10,
      }}
      workspace={{
        privateBuffer,
        beginReview: app.beginReview,
        relative,
        onSearchWorkspace: app.searchWorkspace,
        html: { shown, active: true, onShow },
        markdown: relative.endsWith(".md")
          ? { shown: false, onShow: app.markdown, render: () => null }
          : undefined,
        theme: "dark",
        text,
        saved: initial,
        onChange: setText,
        saving: false,
        onSave: () => app.save(text),
        line: 2,
        column: 2,
        symbols,
        navigation: { onCursor: app.cursor, navigate: app.navigate, jump },
      }}
    />
  );
}

beforeAll(() => {
  Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect(0, 0, 0, 0);
  Element.prototype.scrollIntoView ??= () => undefined;
});
beforeEach(() => {
  vi.clearAllMocks();
  app.navigate.mockReturnValue(true);
  app.claim.mockReturnValue(app.remove);
});
afterEach(cleanup);
const btn = (name: string) => screen.getByRole("button", { name });
const view = () => EditorView.findFromDOM(document.querySelector(".cm-content")!)!;
const menu = async (name: string) => {
  fireEvent.keyDown(btn("Editor commands"), { key: "Enter" });
  return screen.findByRole("menuitem", { name });
};

it("opens replacement from the actual editor toolbar and leaves the scoped buffer unsaved until Save", async () => {
  render(<Harness />);
  fireEvent.click(await menu("Find and replace"));
  const replace = await screen.findByPlaceholderText("Replace");
  fireEvent.change(screen.getByPlaceholderText("Find"), { target: { value: "red" } });
  fireEvent.change(replace, { target: { value: "rose" } });
  await waitFor(() => expect(btn("Replace all").hasAttribute("disabled")).toBe(false));
  fireEvent.click(btn("Replace all"));
  await screen.findByText("Unsaved");
  expect(view().state.doc.toString()).toBe("rose blue rose\ngreen\nend");
  expect(app.save).not.toHaveBeenCalled();
  fireEvent.click(btn("Save"));
  expect(app.save).toHaveBeenCalledExactlyOnceWith("rose blue rose\ngreen\nend");
  expect(app.chatSave).not.toHaveBeenCalled();
  expect(app.chatDirty).not.toHaveBeenCalled();
});

it("jumps to a bounded column and honors a second request for the original location", async () => {
  const pane = render(<Harness />);
  await waitFor(() =>
    expect(view().state.selection.main.head).toBe(originalText.indexOf("green") + 1),
  );
  fireEvent.click(await menu("Go to line and column"));
  const field = await screen.findByLabelText("Line and optional column");
  fireEvent.change(field, { target: { value: "4:99" } });
  expect(btn("Go").hasAttribute("disabled")).toBe(true);
  fireEvent.change(field, { target: { value: "3:99" } });
  fireEvent.keyDown(field, { key: "Enter" });
  await waitFor(() => expect(view().state.selection.main.head).toBe(originalText.length));
  expect(app.cursor).toHaveBeenCalledWith(3, 4, "jump");
  pane.rerender(<Harness jump={1} />);
  expect(view().state.selection.main.head).toBe(originalText.indexOf("green") + 1);
  expect(app.save).not.toHaveBeenCalled();
});

it("preserves read-only search and routes occurrence selection into real CodeMirror ranges", async () => {
  render(<Harness readOnly />);
  act(() => view().dispatch({ selection: { anchor: 0, head: 3 } }));
  const replace = await menu("Find and replace");
  expect(replace.getAttribute("aria-disabled")).toBe("true");
  fireEvent.click(screen.getByRole("menuitem", { name: "Select all occurrences" }));
  await waitFor(() => expect(view().state.selection.ranges).toHaveLength(2));
  expect(app.save).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
});

function symbolHost() {
  return {
    relative: "sample.ts",
    read: vi.fn(async () => "export function outside(){}"),
    index: vi.fn(async () => ["lib.ts"]),
    drafts: () => new Map(),
    search: vi.fn(async () => [{ path: "lib.ts", text: "export function outside(){}" }]),
    open: vi.fn(),
  } satisfies EditorSymbols;
}
const code = "function demo() {}\ndemo();";

it("routes F12 and modifier clicks into scoped navigation without touching T3 files", async () => {
  const symbols = symbolHost();
  render(<Harness initial={code} symbols={symbols} />);
  await waitFor(() => expect(view().state.selection.main.head).toBe(code.lastIndexOf("demo") + 1));
  fireEvent.keyDown(view().contentDOM, { key: "F12" });
  await waitFor(() =>
    expect(symbols.open).toHaveBeenCalledWith(
      expect.objectContaining({ relative: "sample.ts", line: 1, column: 10 }),
    ),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  vi.spyOn(view(), "posAtCoords").mockReturnValue(code.lastIndexOf("demo"));
  fireEvent.mouseDown(view().contentDOM, { button: 0, ctrlKey: true });
  await waitFor(() => expect(symbols.open).toHaveBeenCalledTimes(2));
  expect(app.save).not.toHaveBeenCalled();
  expect(app.chatSave).not.toHaveBeenCalled();
});
it("shows an outline via the editor menu and selects it with the keyboard", async () => {
  const symbols = symbolHost();
  render(<Harness initial={code} symbols={symbols} />);
  fireEvent.click(await menu("Go to symbol in file"));
  await screen.findByText("demo");
  fireEvent.keyDown(screen.getByLabelText("Filter symbols"), { key: "Enter" });
  await waitFor(() =>
    expect(symbols.open).toHaveBeenCalledWith(
      expect.objectContaining({ relative: "sample.ts", line: 1, column: 10 }),
    ),
  );
  expect(symbols.search).not.toHaveBeenCalled();
});
it("lists references on Shift+F12, filters locally and jumps to the chosen occurrence", async () => {
  const symbols = symbolHost();
  render(<Harness initial={code} symbols={symbols} />);
  await waitFor(() => expect(view().state.selection.main.head).toBe(code.lastIndexOf("demo") + 1));
  fireEvent.keyDown(view().contentDOM, { key: "F12", shiftKey: true });
  const dialog = within(await screen.findByRole("dialog"));
  await dialog.findByText("demo();");
  fireEvent.change(screen.getByLabelText("Filter symbols"), { target: { value: "demo();" } });
  fireEvent.click(dialog.getByText("demo();"));
  expect(symbols.open).toHaveBeenCalledWith(
    expect.objectContaining({ relative: "sample.ts", line: 2, column: 1 }),
  );
  expect(symbols.search).toHaveBeenCalledTimes(1);
});
it("debounces workspace symbol queries, opens cross-file locations and leaves call shortcuts alone", async () => {
  const symbols = symbolHost();
  render(<Harness initial={code} symbols={symbols} />);
  await waitFor(() => expect(view().state.selection.main.head).toBe(code.lastIndexOf("demo") + 1));
  fireEvent.keyDown(view().contentDOM, { key: "O", shiftKey: true, ctrlKey: true });
  expect(screen.queryByRole("dialog")).toBeNull();
  fireEvent.keyDown(view().contentDOM, { key: "S", shiftKey: true, ctrlKey: true });
  const input = await screen.findByLabelText("Search workspace symbols");
  fireEvent.change(input, { target: { value: "no" } });
  fireEvent.change(input, { target: { value: "outside" } });
  fireEvent.click(await screen.findByText("outside"));
  expect(symbols.search).toHaveBeenCalledExactlyOnceWith("outside", false, expect.any(String));
  expect(symbols.open).toHaveBeenCalledWith(
    expect.objectContaining({ relative: "lib.ts", line: 1, column: 17 }),
  );
});

it("discards results when the editor is dismissed before the scoped search completes", async () => {
  const symbols = symbolHost();
  let answer!: (matches: { path: string; text: string }[]) => void;
  symbols.search.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        answer = resolve;
      }),
  );
  render(<Harness initial={"\noutside()"} symbols={symbols} />);
  await waitFor(() => expect(view().state.selection.main.head).toBe(2));
  fireEvent.keyDown(view().contentDOM, { key: "F12" });
  await waitFor(() => expect(symbols.search).toHaveBeenCalledOnce());
  fireEvent.keyDown(screen.getByLabelText("Filter symbols"), { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await act(async () => answer([{ path: "lib.ts", text: "function outside(){}" }]));
  expect(symbols.read).not.toHaveBeenCalled();
  expect(symbols.open).not.toHaveBeenCalled();
});

it("copies only selected context with a relative path, inclusive lines and a safe Markdown fence", async () => {
  const text = "hidden\nconst text = `abc`;\n// ```\nend";
  const writeText = vi.fn().mockResolvedValue(undefined);
  const descriptor = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
  try {
    render(<Harness relative="lib/a.ts" initial={text} />);
    await waitFor(() => expect(view().state.selection.main.head).toBe(8));
    act(() =>
      view().dispatch({ selection: { anchor: text.indexOf("end"), head: text.indexOf("const") } }),
    );
    const event = { key: "c", ctrlKey: true, altKey: true };
    fireEvent.keyDown(view().contentDOM, { ...event, repeat: true });
    fireEvent.keyDown(view().contentDOM, { ...event, isComposing: true });
    fireEvent.keyDown(view().contentDOM, { ...event, altKey: false });
    expect(writeText).not.toHaveBeenCalled();
    fireEvent.keyDown(view().contentDOM, event);
    expect(writeText).toHaveBeenCalledExactlyOnceWith(
      "File: lib/a.ts\nLines: 2-3\n\n````ts\nconst text = `abc`;\n// ```\n````",
    );
    fireEvent.click(await menu("Copy path and line"));
    await waitFor(() => expect(writeText).toHaveBeenLastCalledWith("lib/a.ts:2"));
    expect(app.save).not.toHaveBeenCalled();
  } finally {
    if (descriptor) Object.defineProperty(navigator, "clipboard", descriptor);
    else Reflect.deleteProperty(navigator, "clipboard");
  }
});

it("finds the selection in this workspace, falling back to the current word", async () => {
  render(<Harness />);
  await waitFor(() =>
    expect(view().state.selection.main.head).toBe(originalText.indexOf("green") + 1),
  );
  fireEvent.click(await menu("Find in workspace"));
  await waitFor(() => expect(app.searchWorkspace).toHaveBeenLastCalledWith("green"));
  act(() => view().dispatch({ selection: { anchor: 0, head: 8 } }));
  fireEvent.click(await menu("Find in workspace"));
  await waitFor(() => expect(app.searchWorkspace).toHaveBeenLastCalledWith("red blue"));
  expect(app.save).not.toHaveBeenCalled();
});

it("handles word wrap and Markdown preview only in the focused editor and leaves T3 file shortcuts alone", async () => {
  const first = render(<Harness />);
  await waitFor(() => expect(view().state.selection.main.head).toBeGreaterThan(0));
  const target = view().contentDOM;
  fireEvent.keyDown(document.body, { altKey: true, key: "z" });
  fireEvent.keyDown(target, { altKey: true, key: "z", repeat: true });
  expect(app.wrap).not.toHaveBeenCalled();
  fireEvent.keyDown(target, { altKey: true, key: "z" });
  expect(app.wrap).toHaveBeenCalledOnce();
  expect(fireEvent.keyDown(target, { ctrlKey: true, shiftKey: true, key: "V" })).toBe(true);
  expect(fireEvent.keyDown(target, { ctrlKey: true, shiftKey: true, key: "F" })).toBe(true);
  expect(app.markdown).not.toHaveBeenCalled();
  first.unmount();
  render(<Harness relative="docs/sample.md" />);
  await waitFor(() => expect(view().state.selection.main.head).toBeGreaterThan(0));
  fireEvent.keyDown(view().contentDOM, { ctrlKey: true, shiftKey: true, key: "V" });
  expect(app.markdown).toHaveBeenCalledExactlyOnceWith(true);
});

it("steps through unsaved changes with F7 and reverts only the selected block in memory", async () => {
  render(<Harness />);
  await waitFor(() => expect(view().state.selection.main.head).toBeGreaterThan(0));
  act(() =>
    view().dispatch({
      changes: [
        { from: 0, to: 3, insert: "rose" },
        { from: originalText.indexOf("end"), to: originalText.length, insert: "last" },
      ],
      selection: { anchor: 0 },
    }),
  );
  await screen.findByText("Unsaved");
  fireEvent.keyDown(view().contentDOM, { key: "F7" });
  const review = within(await screen.findByRole("dialog"));
  expect(review.getByText("1 of 2")).toBeTruthy();
  const next = review.getByRole("button", { name: "Next change" });
  fireEvent.keyDown(next, { key: "F7", shiftKey: true });
  expect(review.getByText("2 of 2")).toBeTruthy();
  fireEvent.keyDown(next, { key: "F7", repeat: true });
  expect(review.getByText("2 of 2")).toBeTruthy();
  fireEvent.click(review.getByRole("button", { name: "Revert change" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(view().state.doc.toString()).toBe("rose blue red\ngreen\nend");
  expect(app.save).not.toHaveBeenCalled();
  expect(app.chatSave).not.toHaveBeenCalled();
  fireEvent.click(await menu("Review unsaved changes"));
  fireEvent.click(await screen.findByRole("button", { name: "Go to edit" }));
  expect(app.cursor).toHaveBeenCalledWith(1, 1, "jump");
});

it("invalidates a review if the editor state changes before a revert", async () => {
  render(<Harness />);
  await waitFor(() => expect(view().state.selection.main.head).toBeGreaterThan(0));
  act(() => view().dispatch({ changes: { from: 0, to: 3, insert: "blue" } }));
  await screen.findByText("Unsaved");
  fireEvent.click(await menu("Review unsaved changes"));
  await screen.findByRole("dialog");
  act(() => view().dispatch({ changes: { from: 0, to: 4, insert: "other" } }));
  await screen.findByText(/This file changed/);
  expect(screen.queryByRole("button", { name: "Revert change" })).toBeNull();
  expect(view().state.doc.toString().startsWith("other")).toBe(true);
});

it("keeps a private definition local even if its caller accidentally supplies workspace actions", async () => {
  const symbols = symbolHost();
  const pane = render(<Harness relative="private/script.md" privateBuffer symbols={symbols} />);
  await waitFor(() => expect(view().dom.isConnected).toBe(true));
  const container = document.querySelector("[data-private-editor]");
  expect(container?.contains(view().contentDOM)).toBe(true);
  expect(pane.container.innerHTML).not.toContain("/approved/private");
  expect(app.claim).toHaveBeenCalledExactlyOnceWith(container, expect.any(Function));
  expect(
    app.claim.mock.calls[0]![1](new KeyboardEvent("keydown", { ctrlKey: true, key: "p" })),
  ).toBe(true);
  expect(screen.queryByRole("button", { name: "Editor commands" })).toBeNull();
  const outer = vi.fn();
  window.addEventListener("keydown", outer);
  try {
    act(() => view().dispatch({ changes: { from: 0, to: 3, insert: "local" } }));
    await screen.findByText("Unsaved");
    for (const event of [
      { key: "F12" },
      { key: "c", ctrlKey: true, altKey: true },
      { key: "v", ctrlKey: true, shiftKey: true },
      { key: "F7" },
      { key: "F8" },
    ]) {
      fireEvent.keyDown(view().contentDOM, event);
    }
    expect(outer).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(app.focusLine).not.toHaveBeenCalled();
    expect(app.beginReview).not.toHaveBeenCalled();
    expect(app.cursor).not.toHaveBeenCalled();
    expect(app.chatDirty).not.toHaveBeenCalled();
    expect(app.searchWorkspace).not.toHaveBeenCalled();
    expect(app.markdown).not.toHaveBeenCalled();
    expect(symbols.search).not.toHaveBeenCalled();
    expect(symbols.open).not.toHaveBeenCalled();
    fireEvent.keyDown(window, { key: "s", ctrlKey: true });
    expect(app.save).not.toHaveBeenCalled();
    fireEvent.keyDown(view().contentDOM, { key: "f", ctrlKey: true });
    await screen.findByPlaceholderText("Find");
    fireEvent.click(btn("Save"));
    expect(app.save).toHaveBeenCalledExactlyOnceWith("local blue red\ngreen\nend");
    expect(app.chatSave).not.toHaveBeenCalled();
    pane.unmount();
    expect(app.remove).toHaveBeenCalledOnce();
  } finally {
    window.removeEventListener("keydown", outer);
  }
});

it("reviews the editor selection, including a trailing newline but excluding the next line", async () => {
  const save = vi.fn().mockResolvedValue(undefined);
  app.beginReview.mockReturnValue(save);
  render(<Harness relative="src/demo.ts" />);
  act(() => view().dispatch({ selection: { anchor: originalText.indexOf("end"), head: 4 } }));
  fireEvent.click(await menu("Add review note"));
  const modal = within(await screen.findByRole("dialog"));
  expect(modal.getByText("Lines 1-2")).toBeTruthy();
  fireEvent.change(modal.getByLabelText("Review note"), { target: { value: 'Explain "green".' } });
  const preview = modal.getByLabelText<HTMLTextAreaElement>("Draft preview");
  expect(preview.value).toContain('User comment: "Explain \\"green\\"."');
  expect(preview.value).not.toContain("blue");
  fireEvent.click(modal.getByRole("checkbox", { name: "Include selected text" }));
  expect(preview.value).toContain("> blue red\n> green");
  expect(preview.value).not.toContain("/approved/");
  expect(preview.value).not.toContain("> end");
  expect(save).not.toHaveBeenCalled();
  fireEvent.click(modal.getByRole("button", { name: "Create private draft" }));
  await waitFor(() =>
    expect(save).toHaveBeenCalledExactlyOnceWith(preview.value, expect.any(Function)),
  );
  expect(app.save).not.toHaveBeenCalled();
});

it("takes F8 only within the editor, uses the current line and invalidates stale notes", async () => {
  const save = vi.fn();
  app.beginReview.mockReturnValue(save);
  render(<Harness />);
  await waitFor(() =>
    expect(view().state.selection.main.head).toBe(originalText.indexOf("green") + 1),
  );
  fireEvent.keyDown(window, { key: "F8" });
  fireEvent.keyDown(view().contentDOM, { key: "a", ctrlKey: true, shiftKey: true });
  expect(app.beginReview).not.toHaveBeenCalled();
  act(() => view().dispatch({ selection: { anchor: originalText.indexOf("green") + 1 } }));
  fireEvent.keyDown(view().contentDOM, { key: "F8" });
  const modal = within(await screen.findByRole("dialog"));
  expect(modal.getByText("Line 2")).toBeTruthy();
  expect(app.claim).toHaveBeenCalledWith(screen.getByRole("dialog"), expect.any(Function));
  fireEvent.keyDown(modal.getByLabelText("Review note"), { key: "s", ctrlKey: true });
  expect(app.save).not.toHaveBeenCalled();
  fireEvent.click(modal.getByLabelText("Include line text"));
  fireEvent.change(modal.getByLabelText("Review note"), { target: { value: "Review" } });
  expect(modal.getByLabelText<HTMLTextAreaElement>("Draft preview").value).toContain("> green");
  act(() => view().dispatch({ changes: { from: 0, insert: "other" } }));
  await modal.findByText(/source changed/);
  fireEvent.click(modal.getByRole("button", { name: "Create private draft" }));
  expect(save).not.toHaveBeenCalled();
});

it("previews and reloads the live HTML buffer without a chat read or save", async () => {
  render(<Harness relative="site/page.html" />);
  await waitFor(() => expect(view().state.selection.main.head).toBeGreaterThan(0));
  const insert = "<h1>Unsaved draft</h1>";
  act(() => view().dispatch({ changes: { from: 0, to: originalText.length, insert } }));
  fireEvent.keyDown(view().contentDOM, { ctrlKey: true, shiftKey: true, key: "V" });
  const frame = await screen.findByTitle("page.html");
  expect(frame.getAttribute("srcdoc")).toContain(insert);
  fireEvent.click(btn("Reload preview"));
  expect(screen.getByTitle("page.html")).not.toBe(frame);
  fireEvent.click(screen.getByRole("radio", { name: "Source" }));
  await waitFor(() => expect(view().state.doc.toString()).toBe(insert));
  expect(screen.queryByTitle("page.html")).toBeNull();
  expect(app.save).not.toHaveBeenCalled();
  expect(app.chatSave).not.toHaveBeenCalled();
});

it.each([{ privateBuffer: true }, { readOnly: true }])(
  "keeps private and truncated HTML in source mode (%o)",
  async (props) => {
    render(<Harness relative="hidden.html" {...props} />);
    expect(screen.queryByRole("radio", { name: "Preview" })).toBeNull();
    fireEvent.keyDown(view().contentDOM, { ctrlKey: true, shiftKey: true, key: "V" });
    expect(screen.queryByTitle("hidden.html")).toBeNull();
  },
);
