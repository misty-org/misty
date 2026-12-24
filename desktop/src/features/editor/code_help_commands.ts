import { getIndentUnit } from "@codemirror/language";
import { Prec, type Extension } from "@codemirror/state";
import { keymap, type EditorView } from "@codemirror/view";
import { LSPPlugin } from "@codemirror/lsp-client";
import {
  applyTextEdits,
  StaleEditError,
  type LspRange,
  type LspTextEdit,
} from "@misty/work/project/lsp_text_edits";
import {
  readFileEdits,
  readPlaces,
  type CodeFileEdit,
  type CodePlace,
} from "@misty/work/project/lsp_replies";
import { lineChanges } from "@misty/work/project/three_way_merge";
import { uriToRelativePath } from "@misty/work/project/editor_lsp_types";

export type CodeHelpAction = "definition" | "references" | "rename" | "format";

const NAMES: Record<CodeHelpAction, { capability: string; missing: string }> = {
  definition: { capability: "definitionProvider", missing: "find definitions" },
  references: { capability: "referencesProvider", missing: "find references" },
  rename: { capability: "renameProvider", missing: "rename" },
  format: { capability: "documentFormattingProvider", missing: "format this file" },
};
const CHANGED = "The code changed in the meantime. Try again.";

function failure(error: unknown): Error {
  if (error instanceof StaleEditError) return new Error(CHANGED);
  if (error instanceof Error)
    return error.message === "Request timed out"
      ? new Error("Code help took too long to answer. Try again.")
      : error;
  const { code, message } = (error ?? {}) as { code?: number; message?: string };
  // The server noticed that its answer is out of date.
  if (code === -32801 || code === -32802) return new Error(CHANGED);
  return new Error(message || "Code help couldn’t do that.");
}

async function ask(view: EditorView, action: CodeHelpAction, method: string, params: object) {
  const plugin = LSPPlugin.get(view);
  if (!plugin) throw new Error("Code help isn’t running for this file.");
  const { client, uri } = plugin;
  await client.initializing;
  const capabilities = client.serverCapabilities as Record<string, unknown> | null;
  if (!capabilities?.[NAMES[action].capability])
    throw new Error(`This language server can’t ${NAMES[action].missing}.`);
  client.sync();
  return client.request<object, unknown>(method, { textDocument: { uri }, ...params });
}

const cursor = (view: EditorView) => {
  const plugin = LSPPlugin.get(view);
  if (!plugin) throw new Error("Code help isn’t running for this file.");
  return plugin.toPosition(view.state.selection.main.head);
};

export async function findPlaces(
  view: EditorView,
  root: string,
  action: "definition" | "references",
): Promise<CodePlace[]> {
  try {
    const params = {
      position: cursor(view),
      ...(action === "references" ? { context: { includeDeclaration: true } } : {}),
    };
    return readPlaces(root, await ask(view, action, `textDocument/${action}`, params));
  } catch (error) {
    throw failure(error);
  }
}

/** What renaming here would rename, or an error when that isn't possible. */
export async function renameTarget(view: EditorView) {
  try {
    const position = cursor(view);
    const { doc, selection } = view.state;
    const word = view.state.wordAt(selection.main.head);
    let name = word ? doc.sliceString(word.from, word.to) : "";
    const plugin = LSPPlugin.get(view);
    await plugin?.client.initializing;
    const provider = plugin?.client.serverCapabilities?.renameProvider;
    if (provider && typeof provider === "object" && provider.prepareProvider) {
      const reply = (await ask(view, "rename", "textDocument/prepareRename", { position })) as
        (LspRange & { range?: LspRange; placeholder?: string }) | null;
      if (!reply) throw new Error("This can’t be renamed.");
      const range = reply.range ?? (reply.start ? reply : undefined);
      if (reply.placeholder) name = reply.placeholder;
      else if (range && plugin)
        name = doc.sliceString(
          plugin.fromPosition(range.start, doc),
          plugin.fromPosition(range.end, doc),
        );
    }
    if (!name) throw new Error("Put the cursor on a name first.");
    return { name, position, doc };
  } catch (error) {
    throw failure(error);
  }
}

/** Everything that has to change for a new name, in all files. */
export async function renameEdits(
  view: EditorView,
  root: string,
  { position, doc }: Awaited<ReturnType<typeof renameTarget>>,
  newName: string,
): Promise<CodeFileEdit[]> {
  if (view.state.doc !== doc) throw new Error(CHANGED);
  try {
    const reply = await ask(view, "rename", "textDocument/rename", { position, newName });
    const files = readFileEdits(root, reply);
    if (!files.length) throw new Error("There is nothing to rename here.");
    const open = LSPPlugin.get(view)?.client.workspace.files ?? [];
    for (const file of files)
      file.seen = open
        .find((it) => uriToRelativePath(root, it.uri) === file.relative)
        ?.doc.toString();
    return files;
  } catch (error) {
    throw failure(error);
  }
}

/** Formats the file in the editor. Returns whether that changed anything. */
export async function formatFile(view: EditorView): Promise<boolean> {
  const { doc } = view.state;
  const unit = getIndentUnit(view.state);
  try {
    const options = { tabSize: unit, insertSpaces: !/^\t/m.test(doc.toString()) };
    const reply = await ask(view, "format", "textDocument/formatting", { options });
    if (view.state.doc !== doc) throw new StaleEditError();
    const before = doc.toString();
    // Only the lines that differ, so the cursor and marks elsewhere stay where they are.
    const changes = lineChanges(before, applyTextEdits(before, (reply ?? []) as LspTextEdit[]));
    if (!changes.length) return false;
    view.dispatch({ changes, userEvent: "format" });
    return true;
  } catch (error) {
    throw failure(error);
  }
}

/** Tells the server that the file was saved, which is when some look for problems. */
export function fileSaved(view: EditorView): void {
  const plugin = LSPPlugin.get(view);
  if (!plugin) return;
  plugin.client.sync();
  plugin.client.notification("textDocument/didSave", { textDocument: { uri: plugin.uri } });
}

export function codeHelpKeymap(run: (action: CodeHelpAction) => void): Extension {
  const key = (name: string, action: CodeHelpAction) => ({
    key: name,
    preventDefault: true,
    run: () => {
      run(action);
      return true;
    },
  });
  return Prec.high(
    keymap.of([
      key("F12", "definition"),
      key("Shift-F12", "references"),
      key("F2", "rename"),
      {
        // Option types a character on a Mac, so CodeMirror never matches "Shift-Alt-f" there.
        any: (_, event) => {
          if (event.code !== "KeyF" || !event.shiftKey || !event.altKey) return false;
          if (event.metaKey || event.ctrlKey) return false;
          run("format");
          return true;
        },
        preventDefault: true,
      },
    ]),
  );
}
