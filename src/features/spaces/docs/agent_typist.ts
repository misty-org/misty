import { Editor } from "@tiptap/core";
import { Collaboration } from "@tiptap/extension-collaboration";
import { CollaborationCaret } from "@tiptap/extension-collaboration-caret";
import type { JSONContent } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import {
  Awareness,
  applyAwarenessUpdate,
  encodeAwarenessUpdate,
} from "y-protocols/awareness";
import * as Y from "yjs";
import { noteSchemaExtensions } from "@/features/spaces/journal/notes/components/note_schema_extensions";
import { DOCS_FIELD, type DocsRoom } from "./docs_room";

const TYPE_EVERY_MS = 28;
const MAX_STEPS = 40;
const CHARS_PER_STEP = 3;
const LINGER_MS = 1_500;

const RELAY_TO_ROOM = Symbol("docs-agent-to-room");
const RELAY_TO_AGENT = Symbol("docs-room-to-agent");

const pause = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));

export class DocsEditRejected extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

export interface DocsTypist {
  /** The document as Markdown, as the room has it now. */
  read(): string;
  /** Types `replacement` over a passage inside one paragraph, heading or list item. Returns how many places changed. */
  replace(find: string, replacement: string, all: boolean): Promise<number>;
  /** Types Markdown at the end of the document, one block at a time. */
  append(markdown: string): Promise<void>;
  /** Puts the agent's cursor away, after a moment, and leaves the room. */
  leave(): Promise<void>;
}

/**
 * An agent in a document's room, as a person is: its own editor bound to the room under its own
 * name and cursor, so what it writes arrives as typing in everyone's open copy. It is a separate
 * client of the room's document, so its edits never enter the person's undo.
 */
export function joinDocsAsAgent(
  docs: DocsRoom,
  agent: { id: string; name: string; color: string },
): DocsTypist {
  const room = docs.room;
  const doc = new Y.Doc({ gc: true });
  Y.applyUpdate(doc, Y.encodeStateAsUpdate(room.doc));
  const toAgent = (update: Uint8Array, origin: unknown) => {
    if (origin !== RELAY_TO_ROOM) Y.applyUpdate(doc, update, RELAY_TO_AGENT);
  };
  const toRoom = (update: Uint8Array, origin: unknown) => {
    if (origin !== RELAY_TO_AGENT) Y.applyUpdate(room.doc, update, RELAY_TO_ROOM);
  };
  room.doc.on("update", toAgent);
  doc.on("update", toRoom);

  const awareness = new Awareness(doc);
  clearInterval((awareness as unknown as { _checkInterval?: ReturnType<typeof setInterval> })._checkInterval);
  const toPeople = (
    { added, updated, removed }: { added: number[]; updated: number[]; removed: number[] },
  ) => {
    applyAwarenessUpdate(
      room.awareness,
      encodeAwarenessUpdate(awareness, [...added, ...updated, ...removed]),
      "docs-agent",
    );
  };
  awareness.on("update", toPeople);

  const editor = new Editor({
    element: document.createElement("div"),
    extensions: [
      ...noteSchemaExtensions({ collaborative: true, linkProtocols: ["misty-file"] }),
      Collaboration.configure({ document: doc, field: DOCS_FIELD }),
      CollaborationCaret.configure({
        provider: { awareness },
        user: { name: agent.name, color: agent.color },
      }),
    ],
  });
  let left = false;

  const markdown = () => editor.getMarkdown();

  /* Types text at `at` a few characters at a time, the cursor going with it; returns where it ends. */
  const type = async (text: string, at: number): Promise<number> => {
    const characters = [...text];
    const size = Math.max(CHARS_PER_STEP, Math.ceil(characters.length / MAX_STEPS));
    let position = at;
    for (let from = 0; from < characters.length; from += size) {
      const chunk = characters.slice(from, from + size).join("");
      const tr = editor.state.tr.insertText(chunk, position);
      position += chunk.length;
      editor.view.dispatch(tr.setSelection(TextSelection.create(tr.doc, position)));
      if (from + size < characters.length) await pause(TYPE_EVERY_MS);
    }
    return position;
  };

  const find = (needle: string) => {
    const hits: { from: number; to: number }[] = [];
    editor.state.doc.descendants((node, pos) => {
      if (!node.isTextblock) return true;
      const text = node.textBetween(0, node.content.size, "\0", "\0");
      for (let at = text.indexOf(needle); at >= 0; at = text.indexOf(needle, at + needle.length))
        hits.push({ from: pos + 1 + at, to: pos + 1 + at + needle.length });
      return false;
    });
    return hits;
  };

  const plainText = (block: JSONContent) =>
    (block.type === "paragraph" || block.type === "heading") &&
    (block.content ?? []).every((part) => part.type === "text" && !part.marks?.length)
      ? (block.content ?? []).map((part) => part.text ?? "").join("")
      : null;

  return {
    read: markdown,

    async replace(needle, replacement, all) {
      if (!needle) throw new DocsEditRejected("invalid_request", "Say which passage to replace.");
      const hits = find(needle);
      if (!hits.length)
        throw new DocsEditRejected(
          "not_found",
          "That passage isn't in the document. It has to match the text exactly and sit inside one paragraph, heading or list item; read the document again.",
        );
      if (hits.length > 1 && !all)
        throw new DocsEditRejected(
          "ambiguous",
          `That passage appears ${hits.length} times. Include more of the words around it, or set all.`,
        );
      let changed = 0;
      for (const hit of [...hits].reverse()) {
        const tr = editor.state.tr.delete(hit.from, hit.to);
        editor.view.dispatch(tr.setSelection(TextSelection.create(tr.doc, hit.from)));
        if (replacement) await type(replacement, hit.from);
        changed += 1;
        await pause(TYPE_EVERY_MS);
      }
      return changed;
    },

    async append(source) {
      const blocks = editor.markdown?.parse(source).content ?? [];
      for (const block of blocks) {
        const state = editor.state;
        const last = state.doc.lastChild;
        const emptyTail =
          state.doc.childCount === 1 && last?.isTextblock === true && last.content.size === 0;
        const at = emptyTail ? 0 : state.doc.content.size;
        const text = plainText(block);
        if (text !== null) {
          const empty = state.schema.nodeFromJSON({ ...block, content: [] });
          const tr = state.tr;
          if (emptyTail) tr.replaceWith(0, state.doc.content.size, empty);
          else tr.insert(at, empty);
          editor.view.dispatch(tr);
          await type(text, at + 1);
        } else {
          const node = state.schema.nodeFromJSON(block);
          const tr = state.tr;
          if (emptyTail) tr.replaceWith(0, state.doc.content.size, node);
          else tr.insert(at, node);
          editor.view.dispatch(tr);
        }
        await pause(TYPE_EVERY_MS * 4);
      }
    },

    async leave() {
      if (left) return;
      left = true;
      await pause(LINGER_MS);
      awareness.setLocalState(null);
      awareness.off("update", toPeople);
      room.doc.off("update", toAgent);
      doc.off("update", toRoom);
      editor.destroy();
      awareness.destroy();
      doc.destroy();
    },
  };
}
