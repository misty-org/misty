import { CanvasEditor, refreshAssets, type CanvasHostApi } from "@misty/ui/canvas";
import { useEffect, useMemo, useRef } from "react";
import type { EditorState } from "@tiptap/pm/state";
import { yUndoPluginKey } from "@tiptap/y-tiptap";
import * as Y from "yjs";
import { canvasMeta, loadCanvas, saveCanvas } from "@/features/spaces/canvas/canvas_codec";
import { keepFile, makeSaver, readAsset, tell, type Board, type Opening } from "./bridge";
import { answerLinks } from "./links";
import type { LiveBoard } from "./live";

const SCHEME = "misty-artifact:";
/** Changes that open the file are not the person's, so they are neither saved nor undone. */
const OPENING = "opening";

/** The text editor inside the canvas, which holds its one undo stack. */
type Writer = { state: EditorState; can(): { undo?(): boolean; redo?(): boolean }; commands: { undo?(): void; redo?(): void } };
const writer = () => (document.querySelector(".ProseMirror") as (Element & { editor?: Writer }) | null)?.editor;

export function CanvasBoard({ opening, live, onBoard }: { opening: Opening; live: LiveBoard | null; onBoard: (board: Board) => void }) {
  const doc = useMemo(() => {
    if (live) return live.room.doc;
    const made = new Y.Doc();
    made.transact(() => loadCanvas(made, opening.text), OPENING);
    return made;
  }, [live, opening]);
  const assets = useRef(new Map<string, string | null>());

  useEffect(() => {
    const saver = makeSaver(() => saveCanvas(doc));
    saver.start();
    let title = String(canvasMeta(doc).get("title") ?? "");
    let told = "";
    // The editor tidies a file as it opens it: IDs for blocks, a last empty line. That is nobody's edit.
    let touched = false;
    const touch = () => {
      if (touched) return;
      touched = true;
      const editor = writer();
      if (editor) yUndoPluginKey.getState(editor.state)?.undoManager.clear();
      saver.start();
    };
    const touches = ["pointerdown", "keydown", "beforeinput"] as const;
    for (const kind of touches) document.addEventListener(kind, touch, true);
    const changed = (_update?: Uint8Array, from?: unknown) => {
      // What someone else changed is theirs to save.
      if (!touched || live?.isTheirs(from)) return;
      if (opening.editable) saver.changed();
      const now = String(canvasMeta(doc).get("title") ?? "").trim();
      if (now && now !== title) tell({ type: "title", title: (title = now) });
      window.setTimeout(() => {
        const can = writer()?.can();
        const history = { canUndo: Boolean(can?.undo?.()), canRedo: Boolean(can?.redo?.()) };
        if (JSON.stringify(history) === told) return;
        told = JSON.stringify(history);
        tell({ type: "history", ...history });
      }, 0);
    };
    doc.on("update", changed);
    window.addEventListener("pagehide", saver.flush);
    onBoard({ undo: () => writer()?.commands.undo?.(), redo: () => writer()?.commands.redo?.(), send: saver.flush });
    return () => {
      doc.off("update", changed);
      for (const kind of touches) document.removeEventListener(kind, touch, true);
      window.removeEventListener("pagehide", saver.flush);
    };
  }, [doc, live, onBoard, opening.editable]);

  const host = useMemo<CanvasHostApi>(
    () => ({
      async upload(file, onProgress) {
        const saved = await keepFile(file);
        assets.current.set(saved.id, URL.createObjectURL(file));
        onProgress?.(1);
        return { url: SCHEME + saved.id, mime: file.type || "application/octet-stream", size: file.size, name: file.name };
      },
      members: async (query) => {
        const wanted = query.trim().toLowerCase();
        return opening.people.filter((person) => !wanted || person.name.toLowerCase().includes(wanted));
      },
      resolveAsset(src) {
        if (!src.startsWith(SCHEME)) return null;
        const id = src.slice(SCHEME.length);
        const known = assets.current.get(id);
        if (known !== undefined) return known;
        assets.current.set(id, null);
        void readAsset(id).then((data) => {
          assets.current.set(id, data);
          refreshAssets();
        });
        return null;
      },
      api: (url, init) => answerLinks(url, init, opening.canvases),
      linkClick: (url) => tell({ type: "link", url }),
      message(id, values) {
        if (id === "App_LoadingStatus" && values.Status === "Document_Loaded") tell({ type: "opened" });
        if (id === "UI_OpenFile" && typeof values.fileId === "string") tell({ type: "file", id: values.fileId });
      },
    }),
    [opening],
  );

  return (
    <CanvasEditor
      doc={doc}
      awareness={live?.room.awareness}
      user={opening.me}
      role={opening.editable ? "edit" : "view"}
      file={{ id: opening.id, name: opening.name }}
      hostName="Misty"
      host={host}
      importFormats={opening.editable ? ["md", "html", "csv"] : []}
    />
  );
}
