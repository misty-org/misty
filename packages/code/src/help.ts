// Code help for the open file. The language server runs on the computer with the project, and the app
// carries what the two say to each other.
import { LSPPlugin } from "@codemirror/lsp-client";
import type { Extension } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { fileSaved, findPlaces, formatFile, renameEdits, renameTarget } from "@/features/editor/code_help_commands";
import { createLspConnection, type LspConnection } from "@/features/editor/editor_lsp_client";
import { filePathToUri, lspLanguageId } from "@misty/work/project/editor_lsp_types";
import type { CodeAction, CodeHelp } from "./bridge";
import { tell, trouble } from "./tell";

/** Messages to the computer go together, since each trip there takes a while. */
const COLLECT_MS = 60;

let connection: LspConnection | undefined;
let root = "";
let renaming: Awaited<ReturnType<typeof renameTarget>> | undefined;
let sent = 0;
const underWay = new Map<number, { done(): void; failed(error: Error): void }>();

/** What a server says about a name, as Markdown. */
function describe(contents: unknown): string {
  if (typeof contents === "string") return contents;
  if (Array.isArray(contents)) return contents.map(describe).filter(Boolean).join("\n\n");
  if (!contents || typeof contents !== "object") return "";
  const { value, language, kind } = contents as { value?: unknown; language?: unknown; kind?: unknown };
  if (typeof value !== "string") return "";
  if (typeof language === "string") return `\`\`\`${language}\n${value}\n\`\`\``;
  return kind === "plaintext" ? `\`\`\`\n${value}\n\`\`\`` : value;
}

async function hover(view: EditorView) {
  const plugin = LSPPlugin.get(view);
  if (!plugin) throw new Error("Code help isn't running for this file.");
  await plugin.client.initializing;
  plugin.client.sync();
  const reply = await plugin.client.request<object, { contents?: unknown } | null>("textDocument/hover", {
    textDocument: { uri: plugin.uri },
    position: plugin.toPosition(view.state.selection.main.head),
  });
  return describe(reply?.contents).trim();
}

export const helping = {
  begin(help: CodeHelp | null): Extension | undefined {
    if (!help) {
      connection?.leave();
      connection?.client.disconnect();
      connection = undefined;
      return undefined;
    }
    root = help.root;
    connection ??= createLspConnection({
      root,
      targetKey: root,
      waitMs: COLLECT_MS,
      touch: true,
      deliver: (messages) =>
        new Promise<void>((done, failed) => {
          const id = ++sent;
          underWay.set(id, { done, failed });
          tell({ type: "help", id, messages });
        }),
    });
    connection.connect();
    // The person sees it when they ask for something.
    connection.client.initializing.catch(() => undefined);
    return connection.client.plugin(filePathToUri(root, help.relative), lspLanguageId(help.relative));
  },
  heard: (messages: string[]) => messages.forEach((message) => connection?.receive(message)),
  delivered(id: number, problem: string | null) {
    const waiting = underWay.get(id);
    underWay.delete(id);
    if (problem) waiting?.failed(new Error(problem));
    else waiting?.done();
  },
  saved: (view: EditorView) => connection && fileSaved(view),
  async act(view: EditorView, action: CodeAction) {
    try {
      if (action === "format") tell({ type: "formatted", changed: await formatFile(view) });
      else if (action === "describe") tell({ type: "described", text: await hover(view) });
      else if (action === "rename") {
        renaming = await renameTarget(view);
        tell({ type: "renaming", name: renaming.name });
      } else tell({ type: "places", of: action, places: await findPlaces(view, root, action) });
    } catch (error) {
      trouble(error);
    }
  },
  async rename(view: EditorView, name: string) {
    if (!renaming) return;
    try {
      tell({ type: "renamed", name: renaming.name, files: await renameEdits(view, root, renaming, name) });
    } catch (error) {
      trouble(error);
    }
  },
};
