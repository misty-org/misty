import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Compartment } from "@codemirror/state";
import { EditorView, runScopeHandlers } from "@codemirror/view";
import { useEffect, useRef, useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  invoke: vi.fn(),
  emit: undefined as ((payload: unknown) => void) | undefined,
}));
const notify = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke: native.invoke }));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_name: string, listener: (event: { payload: unknown }) => void) => {
    native.emit = (payload) => listener({ payload });
    return () => {};
  },
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify }));

import { CodePlacesList } from "./CodePlacesList";
import { showFoundPlaces } from "@misty/work/project/code_places_store";
import {
  selectTargetDiagnostics,
  useEditorDiagnosticsStore,
} from "@misty/work/project/editor_diagnostics_store";
import { setProjectLspTrusted } from "./editor_lsp_trust";
import { useEditorCodeLsp } from "./EditorCodeLspHost";
import type { ProjectTarget } from "./project_access";

Range.prototype.getClientRects = () => [] as unknown as DOMRectList;

interface Message {
  id?: number;
  method: string;
  params: Record<string, never>;
  mistyClient: string;
}
let sent: Message[];
let answers: Record<string, unknown>;
/** What the server says when it can't be reached. */
let down: string | undefined;
let project = 0;
let target: ProjectTarget & { root: string };
let view: EditorView;
let saved: () => void;
const onOpenFile = vi.fn();
const onApplyEdits = vi.fn(async () => ({ unsaved: 1 }));

const event = (body: object) =>
  native.emit!({
    targetKey: `local:${target.root}`,
    event: { root: target.root, language: "typescript", ...body },
  });
const say = (message: object) => event({ kind: "message", payload: JSON.stringify(message) });
const status = (state: string, detail: string | null = null) =>
  act(async () => event({ kind: "status", state, detail }));
const settle = () => act(() => new Promise<void>((resolve) => setTimeout(resolve, 20)));
const uri = (file: string) => `file://${target.root}/${file}`;
const range = (line: number, from: number, to: number) => ({
  start: { line, character: from },
  end: { line, character: to },
});
const methods = () => sent.map((message) => message.method);

function Host({ doc }: { doc: string }) {
  const parent = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState<EditorView | null>(null);
  const [slot] = useState(() => new Compartment());
  useEffect(() => {
    view = new EditorView({ doc, extensions: slot.of([]), parent: parent.current! });
    setShown(view);
    return () => view.destroy();
  }, [doc, slot]);
  const help = useEditorCodeLsp({
    target,
    relative: "a.ts",
    readOnly: false,
    view: shown,
    viewKey: "view",
    onOpenFile,
    onApplyEdits,
  });
  saved = help.saved;
  useEffect(() => {
    shown?.dispatch({ effects: slot.reconfigure(help.extensions) });
  }, [help.extensions, shown, slot]);
  return (
    <>
      {help.banner}
      {help.headerExtra}
      {help.dialogs}
      <div ref={parent} />
      <CodePlacesList
        viewKey="view"
        readText={async () => "first line\nsecond line\n"}
        onOpen={onOpenFile}
      />
    </>
  );
}

async function openEditor(doc = "const one = 1;\n") {
  render(<Host doc={doc} />);
  await vi.waitFor(() => expect(screen.getByLabelText("Code help")).toBeTruthy());
  await settle();
}
async function press(key: string, modifiers: KeyboardEventInit = {}) {
  act(() => {
    runScopeHandlers(view, new KeyboardEvent("keydown", { key, ...modifiers }), "editor");
  });
  await settle();
}

beforeEach(() => {
  target = { kind: "local", root: `/w${++project}` } as typeof target;
  setProjectLspTrusted(`local:${target.root}`, true);
  sent = [];
  down = undefined;
  answers = {
    initialize: {
      capabilities: {
        textDocumentSync: { openClose: true, change: 1, save: true },
        definitionProvider: true,
        referencesProvider: true,
        renameProvider: true,
        documentFormattingProvider: true,
      },
    },
  };
  native.invoke
    .mockReset()
    .mockImplementation(async (command: string, args: { message: string }) => {
      if (command === "editor_lsp_send") {
        if (down) throw new Error(down);
        const message = JSON.parse(args.message) as Message;
        sent.push(message);
        if (message.id !== undefined && message.method in answers)
          queueMicrotask(() =>
            say({
              id: message.id,
              result: answers[message.method],
              mistyClient: message.mistyClient,
            }),
          );
        return undefined;
      }
      return {
        language: "typescript",
        state: "running",
        binary: "x",
        installHint: null,
        canInstall: false,
        detail: null,
      };
    });
});
afterEach(() => {
  cleanup();
  showFoundPlaces("view", undefined);
  vi.clearAllMocks();
});

it("opens a definition in another file at its line", async () => {
  await openEditor();
  answers["textDocument/definition"] = { uri: uri("lib/b.ts"), range: range(6, 4, 7) };
  await press("F12");
  expect(onOpenFile).toHaveBeenCalledWith({ relative: "lib/b.ts", line: 7, column: 5 });
});

it("says so when a definition is outside the project", async () => {
  await openEditor();
  answers["textDocument/definition"] = [{ uri: "file:///usr/lib.d.ts", range: range(6, 4, 7) }];
  await press("F12");
  expect(onOpenFile).not.toHaveBeenCalled();
  expect(notify).toHaveBeenCalledWith({ message: expect.stringMatching(/outside the project/) });
});

it("lists references from files that aren't open, with their lines", async () => {
  await openEditor();
  answers["textDocument/references"] = [
    { uri: uri("a.ts"), range: range(0, 6, 9) },
    { uri: uri("lib/b.ts"), range: range(1, 0, 3) },
  ];
  await press("F12", { shiftKey: true });
  expect(screen.getByText("References, 2")).toBeTruthy();
  fireEvent.click(await screen.findByText("second line"));
  expect(onOpenFile).toHaveBeenCalledWith({ relative: "lib/b.ts", line: 2, column: 1 });
});

it("renames across files with what the server saw of the open ones", async () => {
  await openEditor();
  act(() => view.dispatch({ changes: { from: 14, insert: " //" }, selection: { anchor: 7 } }));
  const edit = { range: range(0, 6, 9), newText: "two" };
  answers["textDocument/rename"] = { changes: { [uri("a.ts")]: [edit], [uri("b.ts")]: [edit] } };
  await press("F2");
  fireEvent.change(screen.getByRole("textbox", { name: "Name" }), { target: { value: "two" } });
  fireEvent.click(screen.getByRole("button", { name: "Rename" }));
  await settle();
  expect(onApplyEdits).toHaveBeenCalledWith(
    [
      { relative: "a.ts", seen: "const one = 1; //\n", edits: [edit] },
      { relative: "b.ts", seen: undefined, edits: [edit] },
    ],
    "one",
  );
  expect(notify).toHaveBeenCalledWith({
    message: "Renamed in 2 files. Save the open ones to keep it.",
  });
});

it("formats only the lines that differ, after sending the latest text", async () => {
  await openEditor("a\nb \nc\n");
  act(() => view.dispatch({ changes: { from: 0, insert: "x" }, selection: { anchor: 7 } }));
  answers["textDocument/formatting"] = [{ range: range(1, 1, 2), newText: "" }];
  // What a Mac sends for ⇧⌥F.
  await press("Ï", { shiftKey: true, altKey: true, code: "KeyF", keyCode: 70 });
  expect(view.state.doc.toString()).toBe("xa\nb\nc\n");
  const order = methods();
  expect(order.indexOf("textDocument/didChange")).toBeLessThan(
    order.indexOf("textDocument/formatting"),
  );
});

it("tells the server about a save, with the text first", async () => {
  await openEditor();
  act(() => view.dispatch({ changes: { from: 0, insert: "x" } }));
  act(() => saved());
  await settle();
  expect(methods().slice(-2)).toEqual(["textDocument/didChange", "textDocument/didSave"]);
});

it("ignores answers for other windows and shows problems meant for everyone", async () => {
  await openEditor();
  const problem = { range: range(0, 0, 5), severity: 1, message: "Wrong" };
  await act(async () => {
    say({ id: sent[0]!.id, error: { message: "not yours" }, mistyClient: "other|page" });
    say({
      method: "textDocument/publishDiagnostics",
      params: { uri: uri("a.ts"), version: 9, diagnostics: [problem] },
    });
  });
  const { byTarget } = useEditorDiagnosticsStore.getState();
  expect(selectTargetDiagnostics(byTarget, `local:${target.root}`)).toHaveLength(1);
  expect(view.dom.querySelector(".cm-lintRange-error")).not.toBeNull();
});

it("goes on after the server restarted by itself", async () => {
  await openEditor();
  const before = sent.length;
  await status("restarting");
  await status("running");
  answers["textDocument/definition"] = { uri: uri("b.ts"), range: range(0, 0, 1) };
  await press("F12");
  expect(onOpenFile).toHaveBeenCalled();
  expect(methods().slice(before)).toEqual(["textDocument/definition"]);
});

it("offers to restart a server that gave up, then sends the open files again", async () => {
  await openEditor();
  await status("crashed", "It broke.");
  down = "Language server is not running.";
  await press("F12");
  expect(notify).toHaveBeenCalledWith({ tone: "error", message: down });
  down = undefined;
  sent = [];
  fireEvent.click(screen.getByRole("button", { name: "Restart server" }));
  await settle();
  expect(methods()).toEqual(["initialize", "initialized", "textDocument/didOpen"]);
});
