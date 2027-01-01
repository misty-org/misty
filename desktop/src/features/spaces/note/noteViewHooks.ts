import { useCallback, useEffect, useState } from "react";
import { useLocation } from "react-router-dom";
import type * as Y from "yjs";
import { notify } from "@misty-ui/desktop";
import { noteFromState, type NoteApi, type NoteVersion } from "@features/spaces/note/noteEditor";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import { useLibrary } from "@features/spaces/library/LibraryProvider";
import { blocksOf, reconcileNotebook } from "./notebookBlocks";
import { fateOf } from "./noteMissing";

/** A link to a block opens the note at it. */
export function useBlockFromAddress(api: NoteApi | null) {
  const { hash, key } = useLocation();
  const block = new URLSearchParams(hash.replace(/^#/, "")).get("block");
  useEffect(() => {
    if (!api || !block || block.length > 128) return;
    const frame = requestAnimationFrame(() => {
      if (!api.showBlock(block)) notify({ message: "That part of the note is gone." });
    });
    return () => cancelAnimationFrame(frame);
  }, [api, block, key]);
}

/** Keeps the blocks on a notebook's own note in step with the notes in it. */
export function useNotebookBlocks(doc: Y.Doc, notebook: Artifact, editable: boolean) {
  const { spaceId, shelf, loaded } = useLibrary();
  const active = notebook.notebook === true && editable && loaded;
  useEffect(() => {
    if (!active) return;
    let live = true;
    const open = shelf
      .childrenOf(notebook.id)
      .filter((note) => note.shared && !note.id.startsWith("pending_"))
      .map((note) => note.id);
    const left = (id: string) => {
      const note = shelf.find(id);
      return note ? note.notebook_id !== notebook.id || !note.shared : false;
    };
    reconcileNotebook(doc, open, left);
    for (const id of blocksOf(doc)) {
      if (shelf.find(id)) continue;
      // Deleted, or private to someone else. In Trash it keeps its place until it is restored.
      void fateOf(spaceId, id).then((fate) => {
        if (live && fate === null)
          reconcileNotebook(doc, open, (gone) => gone === id || left(gone));
      });
    }
    return () => {
      live = false;
    };
  }, [active, doc, notebook.id, shelf, spaceId]);
}

interface Looking {
  version: NoteVersion;
  state: Uint8Array;
  doc: Y.Doc;
}

/** The earlier version of the note being looked at, with a document of its own. */
export function useLooking() {
  const [looking, setLooking] = useState<Looking | null>(null);
  const look = useCallback((version: NoteVersion | null, state?: Uint8Array) => {
    setLooking(version && state ? { version, state, doc: noteFromState(state) } : null);
  }, []);
  const old = looking?.doc;
  useEffect(() => () => old?.destroy(), [old]);
  return [looking, look] as const;
}
