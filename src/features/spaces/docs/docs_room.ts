import { Editor } from "@tiptap/core";
import { prosemirrorJSONToYXmlFragment, yXmlFragmentToProseMirrorRootNode } from "@tiptap/y-tiptap";
import { FILE_META, type BridgeRoom, type FileRoomSession, type RoomEvent } from "@misty/sdk";
import * as Y from "yjs";
import { sealedFileOpener } from "@/features/spaces/apps/sealed_rooms";
import { noteSchemaExtensions } from "@/features/spaces/journal/notes/components/note_schema_extensions";

/** The Y.XmlFragment the document's rich text lives in, inside the file's sealed room. */
export const DOCS_FIELD = "content";

const DOCS_APP = "docs";

export interface DocsRoomState {
  /** Everyone who can see this document can see it; only `editable` people can change it. */
  editable: boolean;
  /** The first writer has put the file's text into the room. */
  loaded: boolean;
  connected: boolean;
}

export interface DocsRoom {
  room: BridgeRoom;
  /** Resolves once the room has the document in it. */
  ready: Promise<void>;
  state(): DocsRoomState;
  onState(listener: (state: DocsRoomState) => void): () => void;
  /** The document as Markdown, as the room has it now. */
  markdown(): string;
  /** Replaces the whole document with this Markdown, as one change everyone in the room sees. */
  replace(markdown: string): void;
  close(): void;
}

const decoder = new TextDecoder();
const encoder = new TextEncoder();

/**
 * A Markdown artifact's live room: the same sealed room an app would open for the file, with the
 * document as a Y.XmlFragment so the editor's Collaboration extension can bind to it. This host is
 * the "app" that loads the file's Markdown into the room and writes the room back out as Markdown
 * whenever the room asks (its quiet saves, and when the last editor leaves).
 */
export async function openDocsRoom(
  spaceId: string,
  fileId: string,
  options: { signal?: AbortSignal; notice(message: string): void },
): Promise<DocsRoom> {
  const schema = new Editor({
    extensions: noteSchemaExtensions({ collaborative: true, linkProtocols: ["misty-file"] }),
    content: "",
  });
  let session: FileRoomSession | null = null;
  let closed = false;
  let state: DocsRoomState = { editable: false, loaded: false, connected: false };
  const listeners = new Set<(state: DocsRoomState) => void>();
  let resolveReady!: () => void;
  const ready = new Promise<void>((resolve) => {
    resolveReady = resolve;
  });
  ready.catch(() => undefined);

  const set = (next: Partial<DocsRoomState>) => {
    state = { ...state, ...next };
    for (const listener of [...listeners]) listener(state);
    if (state.loaded) resolveReady();
  };

  const markdownJSON = (markdown: string) => schema.markdown!.parse(markdown);

  const load = (version: number, data: ArrayBuffer) => {
    const room = session?.room;
    if (!room) return;
    const meta = room.doc.getMap<unknown>(FILE_META);
    if (meta.get("loaded") !== undefined) return;
    const scratch = new Y.Doc({ gc: true });
    try {
      prosemirrorJSONToYXmlFragment(
        schema.schema,
        markdownJSON(decoder.decode(new Uint8Array(data))),
        scratch.getXmlFragment(DOCS_FIELD),
      );
      const update = Y.encodeStateAsUpdate(scratch);
      room.doc.transact(() => {
        Y.applyUpdate(room.doc, update);
        meta.set("loaded", version);
      });
    } finally {
      scratch.destroy();
    }
  };

  const markdownOf = (doc: Y.Doc) =>
    schema.markdown!.serialize(
      yXmlFragmentToProseMirrorRootNode(doc.getXmlFragment(DOCS_FIELD), schema.schema).toJSON(),
    );

  const onEvent = (event: RoomEvent) => {
    if (closed) return;
    switch (event.type) {
      case "file":
        set({ editable: event.editable === true, loaded: event.loaded === true });
        return;
      case "connection":
        set({ connected: event.connected });
        return;
      case "load":
        try {
          load(event.version, event.data);
        } catch (cause) {
          options.notice(
            `This document couldn't be opened live. ${cause instanceof Error ? cause.message : ""}`.trim(),
          );
        }
        return;
      case "serialize": {
        const room = session?.room;
        if (!room) return;
        try {
          void session?.serialized(event.request, encoder.encode(markdownOf(room.doc)));
        } catch (cause) {
          session?.serializeFailed(event.request, cause instanceof Error ? cause.message : "It couldn't be saved.");
        }
        return;
      }
      case "problem":
        options.notice(event.message);
        return;
      default:
        return;
    }
  };

  try {
    session = await sealedFileOpener(spaceId, DOCS_APP, { notice: options.notice })(
      fileId,
      { gc: true, text: null, ...(options.signal ? { signal: options.signal } : {}) },
      onEvent,
      (error) => options.notice(error.message),
    );
  } catch (cause) {
    schema.destroy();
    throw cause;
  }
  const room = session.room;
  room.onConnection((connected) => set({ connected }));
  session.started();

  return {
    room,
    ready,
    state: () => state,
    onState(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    markdown: () => markdownOf(room.doc),
    replace(markdown) {
      if (closed || !state.editable) return;
      const scratch = new Y.Doc({ gc: true });
      try {
        prosemirrorJSONToYXmlFragment(
          schema.schema,
          markdownJSON(markdown),
          scratch.getXmlFragment(DOCS_FIELD),
        );
        const fragment = room.doc.getXmlFragment(DOCS_FIELD);
        room.doc.transact(() => {
          fragment.delete(0, fragment.length);
          const next = scratch.getXmlFragment(DOCS_FIELD).toArray().map((node) => node.clone());
          fragment.insert(0, next as Y.XmlElement[]);
        });
      } finally {
        scratch.destroy();
      }
    },
    close() {
      if (closed) return;
      closed = true;
      listeners.clear();
      session?.close();
      schema.destroy();
    },
  };
}
