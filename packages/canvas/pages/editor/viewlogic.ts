// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// What the block node views did besides drawing, for the host app's own views (`views.ts`):
// unfurling link cards, embedding, the file card's actions, image uploads and sizing, and the
// pointer and visibility rules of the wide blocks (database, board, spreadsheet, chart).
import type { Editor } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { yUndoPluginKey } from "@tiptap/y-tiptap";
import { useEffect, useRef, useState, type RefObject } from "react";
import { bridge, type Bridge } from "../lib/bridge";
import { createThread, newThreadId } from "../lib/comments";
import { hostOf, resolveEmbed } from "../lib/embeds";
import { toast, useStore } from "../lib/store";
import { cardImageSrc, previewAttrs, unfurlFor } from "../lib/unfurl";
import { uploadInto, uploadNow, uploadStore, type UploadState } from "../lib/uploads";
import { safeHref } from "../lib/urls";
import { newBlockId } from "./blockId";
import { copyLinkTo } from "./blockLink";
import { fileActions, type FileAction, type FileActionId } from "./files/actions";
import { FILE_EVENT, fileDisplay, fileKind, fmtSize, hasBytes, openUrl, type FileDisplay, type FileKind } from "./files/kind";
import { clampWidth } from "./imagelayout";
import type { ImageAlign } from "./nodes";

// ---------- link card (bookmark) ----------

export type UnfurlPhase = "idle" | "loading" | "failed";

/** UNF-01: a card a person just inserted asks the host for its preview and writes it into the
 *  card's attributes; while it loads, and if it fails, the card is its hostname. */
export function useBookmarkUnfurl(url: string, editor: Editor, updateAttributes: (a: Record<string, unknown>) => void): UnfurlPhase {
  const [phase, setPhase] = useState<UnfurlPhase>("idle");
  useEffect(() => {
    const p = editor.isEditable ? unfurlFor(url) : null;
    if (!p) return;
    let live = true;
    setPhase("loading");
    void p.then((preview) => {
      if (!live) return;
      if (!preview) return setPhase("failed");
      updateAttributes(previewAttrs(url, preview));
      setPhase("idle");
    });
    return () => {
      live = false;
    };
  }, [url, editor, updateAttributes]);
  return phase;
}

/** What a link card shows: its title and site, falling back to the hostname, and its image's safe address. */
export function bookmarkFacts(attrs: Record<string, unknown>) {
  const url = String(attrs.url ?? "");
  const host = hostOf(url);
  return {
    url,
    href: safeHref(url),
    title: String(attrs.title || "") || host,
    description: String(attrs.description ?? ""),
    site: String(attrs.site || "") || host,
    image: cardImageSrc(String(attrs.image ?? "")),
  };
}

// ---------- embed ----------

/** The attributes that embed `draft` (YouTube, Vimeo, Loom, Figma, Google Maps), or null when it can't be embedded. */
export function embedAttrsFor(draft: string, title?: string): { url: string; provider: string; title: string } | null {
  const r = resolveEmbed(draft);
  if (!r) return null;
  return { url: draft.trim(), provider: r.provider, title: title || hostOf(draft) };
}

// ---------- uploads ----------

/** Local upload state for a node's transient `upload` attr (only the uploader has it). */
export function useUpload(node: PMNode): [string | null, UploadState | undefined] {
  const id = (node.attrs.upload as string | null) ?? null;
  const all = useStore(uploadStore);
  return [id, id ? all[id] : undefined];
}

// ---------- file card ----------

/** A colour for a file's tile by what it is. */
export function fileTone(mime: string, name: string): string {
  if (/pdf/.test(mime) || /\.pdf$/i.test(name)) return "red";
  if (/sheet|csv|excel/.test(mime) || /\.(xlsx?|csv)$/i.test(name)) return "green";
  if (/presentation|powerpoint/.test(mime)) return "amber";
  if (/^(image|video|audio)\//.test(mime)) return "purple";
  if (/zip|compressed/.test(mime)) return "gray";
  return "blue";
}

export interface FileFacts {
  name: string;
  size: number;
  url: string;
  mime: string;
  kind: FileKind;
  display: FileDisplay;
  /** Its bytes are there (uploaded, not still in flight). */
  ready: boolean;
  canDownload: boolean;
  /** "PDF, 3 pages, 1.2 MB" parts, in order (the view joins them). */
  meta: string[];
}

/** What a file card shows about a `fileAttachment` node. `pages` is the PDF's page count once known. */
export function fileFacts(node: PMNode, pages = 0): FileFacts {
  const { name, size, url, mime } = node.attrs as { name: string; size: number; url: string; mime: string };
  const kind = fileKind(mime, name);
  const ext = (name.split(".").pop() ?? "").toUpperCase();
  return {
    name,
    size: Number(size),
    url,
    mime,
    kind,
    display: fileDisplay(node.attrs.display, kind),
    ready: hasBytes(url) && !node.attrs.upload,
    canDownload: bridge.session?.perms?.download !== false,
    meta: [ext, kind === "pdf" && pages ? `${pages} ${pages === 1 ? "page" : "pages"}` : "", fmtSize(Number(size))].filter(Boolean),
  };
}

/** The actions a file card (or the block menu, `inBlockMenu`) offers for this node. */
export function fileActionsFor(editor: Editor, node: PMNode, inBlockMenu: boolean): FileAction[] {
  const f = fileFacts(node);
  return fileActions({ kind: f.kind, display: f.display, role: bridge.env?.role ?? (editor.isEditable ? "edit" : "view"), editable: editor.isEditable, canDownload: f.canDownload, hasFile: f.ready, inBlockMenu });
}

/** What the file card's own view does for the actions that need it. */
export interface FileViewHooks {
  /** Opens the preview (`expand`: full screen, at `page`). */
  open(expand: boolean, page?: number): void;
  /** Starts renaming in place. */
  rename(): void;
  /** True while a replacement uploads. */
  busy?(on: boolean): void;
}

/** Runs a file card action. Each is its own undo step (not merged with typing just before it). */
export function runFileAction(id: FileActionId, editor: Editor, node: PMNode, pos: number | undefined, updateAttributes: (a: Record<string, unknown>) => void, view: FileViewHooks): void {
  const { name, url } = node.attrs as { name: string; url: string };
  yUndoPluginKey.getState(editor.state)?.undoManager?.stopCapturing();
  switch (id) {
    case "preview":
      return view.open(false);
    case "expand":
      return view.open(true);
    case "display": {
      const display = fileDisplay(node.attrs.display, fileKind(node.attrs.mime, name));
      return updateAttributes({ display: display === "preview" ? "card" : "preview" });
    }
    case "download": {
      const a = document.createElement("a");
      a.href = safeHref(openUrl(url)) ?? "";
      a.download = name;
      a.rel = "noopener";
      a.click();
      return;
    }
    case "copy": {
      const link = new URL(url, window.location.href).toString();
      void navigator.clipboard?.writeText(link).then(
        () => toast("Link copied", { icon: "link" }),
        () => toast("Couldn't copy the link", { icon: "triangle-alert" }),
      );
      return;
    }
    case "rename":
      return view.rename();
    case "replace":
      return bridge.pickFile("*/*", async (f) => {
        view.busy?.(true);
        try {
          const r = await uploadNow(f);
          updateAttributes({ url: r.url, name: f.name, size: f.size, mime: r.mime || f.type });
          toast(`Replaced with “${f.name}”`, { icon: "refresh-cw" });
        } catch {
          toast("The file didn't upload. Try again.", { icon: "triangle-alert" });
        } finally {
          view.busy?.(false);
        }
      });
    case "comment": {
      const tid = newThreadId();
      createThread(bridge.doc, tid, name || "File");
      return bridge.openThread(tid);
    }
    case "delete": {
      if (pos === undefined) return;
      editor.chain().focus().deleteRange({ from: pos, to: pos + node.nodeSize }).run();
      toast(`Deleted “${name || "file"}”`, { icon: "trash-2", action: { label: "Undo", run: () => editor.commands.undo() } });
      return;
    }
  }
}

/** The block menu and Enter on a selected card reach the card's view through this DOM event: the
 *  view marks its root with `data-file-view` and listens with `useFileEvents`. */
export function sendFileAction(editor: Editor, pos: number, id: FileActionId): void {
  const dom = editor.view.nodeDOM(pos) as HTMLElement | null;
  dom?.querySelector("[data-file-view]")?.dispatchEvent(new CustomEvent(FILE_EVENT, { detail: id }));
}

/** Calls `act` for each file action sent to the element in `ref` (see `sendFileAction`). */
export function useFileEvents(ref: RefObject<HTMLElement | null>, act: (id: FileActionId) => void): void {
  const actRef = useRef(act);
  actRef.current = act;
  useEffect(() => {
    const el = ref.current;
    const f = (e: Event) => actRef.current((e as CustomEvent<FileActionId>).detail);
    el?.addEventListener(FILE_EVENT, f);
    return () => el?.removeEventListener(FILE_EVENT, f);
  }, [ref]);
}

export interface ViewItem {
  kind: FileKind;
  name: string;
  size: number;
  url: string;
  pos: number;
  caption?: string;
}

/** Attachments (or images) of the canvas, in document order: what a viewer steps through. */
export function collectItems(editor: Editor, family: "file" | "image"): ViewItem[] {
  const out: ViewItem[] = [];
  editor.state.doc.descendants((n, pos) => {
    if (family === "file" && n.type.name === "fileAttachment" && n.attrs.url) {
      out.push({ kind: fileKind(n.attrs.mime, n.attrs.name), name: n.attrs.name || "Untitled file", size: Number(n.attrs.size) || 0, url: n.attrs.url, pos });
    } else if (family === "image" && n.type.name === "image" && n.attrs.src) {
      out.push({ kind: "image", name: n.attrs.alt || n.attrs.caption || "Image", size: 0, url: n.attrs.src, pos, caption: n.attrs.caption });
    }
    return !n.isAtom;
  });
  return out;
}

/** The inline PDF preview's height: 70 % of the viewport at most 900 by default, kept within 240 to 1600. */
export const defaultPreviewHeight = () => Math.min(900, Math.round(window.innerHeight * 0.7));
export const clampPreviewHeight = (h: number) => Math.max(240, Math.min(1600, Math.round(h)));

// ---------- image ----------

/** The image toolbar's sizes: name and width in % of the text column. */
export const IMAGE_SIZES: [string, number][] = [
  ["Small", 33],
  ["Medium", 60],
  ["Large", 100],
];

/** An image node's layout: its width (null = full) and alignment. */
export function imageLayout(attrs: Record<string, unknown>): { width: number | null; align: ImageAlign } {
  const align = (["left", "center", "right"].includes(String(attrs.align)) ? attrs.align : "center") as ImageAlign;
  return { width: clampWidth(attrs.width), align };
}

/** The attrs that set an image's width (full width is stored as none). */
export const imageWidthAttrs = (w: number) => ({ width: w >= 100 ? null : w });

/** The attrs that set an image's alignment (centre is stored as none). */
export const imageAlignAttrs = (a: ImageAlign) => ({ align: a === "center" ? null : a });

/** The width (in % of the column) for a pointer at `clientX` while dragging the corner handle. */
export function widthAtPointer(align: ImageAlign, clientX: number, figure: DOMRect, column: DOMRect): number {
  const px = align === "center" ? (clientX - (figure.left + figure.width / 2)) * 2 : align === "right" ? figure.right - clientX : clientX - figure.left;
  return clampWidth(Math.round((px / column.width) * 100)) ?? 100;
}

/** The width after an arrow key on the focused handle (5 % a step), or null for another key. */
export function widthAfterKey(key: string, width: number | null): number | null {
  const step = key === "ArrowLeft" || key === "ArrowDown" ? -5 : key === "ArrowRight" || key === "ArrowUp" ? 5 : 0;
  return step ? (clampWidth((width ?? 100) + step) ?? 100) : null;
}

/** Fills an empty image node with a picked or dropped picture. */
export function fillImage(editor: Editor, file: File | undefined, alt: string, updateAttributes: (a: Record<string, unknown>) => void): void {
  if (!file || !/^image\//.test(file.type)) return;
  uploadInto(editor, file, (a) => updateAttributes({ ...a, alt: alt || file.name.replace(/\.[^.]+$/, "") }));
}

/** Replaces an image's picture; resolves when done (a failure is shown as a notice). */
export async function replaceImage(file: File | undefined, updateAttributes: (a: Record<string, unknown>) => void): Promise<void> {
  if (!file || !/^image\//.test(file.type)) return;
  try {
    const r = await uploadNow(file);
    updateAttributes({ src: r.url });
  } catch {
    toast("The image didn't upload. Try again.", { icon: "triangle-alert" });
  }
}

// ---------- wide blocks (database, board, spreadsheet, chart) ----------

/**
 * Database and board blocks are draggable atoms, so a press-and-move anywhere inside them would
 * start a native drag of the whole block, cancelling the block's own pointer drags (moving
 * shapes, resizing columns, kanban cards). The node stops being draggable for the length of a
 * press that starts inside the content; reordering still works from the gutter handle. Put the
 * ref on the view's content element.
 */
export function useContentOwnsDrag<T extends HTMLElement>() {
  const ref = useRef<T | null>(null);
  useEffect(() => {
    const inner = ref.current;
    const node = inner?.closest<HTMLElement>('[draggable="true"]');
    if (!inner || !node) return;
    const down = (e: PointerEvent) => {
      if (e.target instanceof globalThis.Node && inner.contains(e.target)) node.draggable = false;
    };
    const up = () => {
      node.draggable = true;
    };
    inner.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up, true);
    window.addEventListener("pointercancel", up, true);
    return () => {
      inner.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up, true);
      window.removeEventListener("pointercancel", up, true);
      node.draggable = true;
    };
  }, []);
  return ref;
}

/** PSYNC-03: within one screen of the viewport (a heavy view may wait until then). */
export function useNearView(ref: RefObject<HTMLElement | null>) {
  const [near, setNear] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof IntersectionObserver === "undefined") return setNear(true);
    const io = new IntersectionObserver((es) => setNear(es.some((e) => e.isIntersecting)), { rootMargin: "100% 0px" });
    io.observe(el);
    return () => io.disconnect();
  }, [ref]);
  return near;
}

/** The person present with the lowest client id (repairs a linked spreadsheet's rows on open). */
export const isLeader = (b: Bridge = bridge) => {
  const ids = [...(b.awareness?.getStates().keys() ?? [])];
  return !ids.length || Math.min(...ids) >= b.doc.clientID;
};

/** BRD-21: "Copy link to shape" links to the board block (giving it a `blockId` if it has none) with the shape named. */
export function linkToShape(editor: Editor, getPos: () => number | undefined, shapeId: string): void {
  const at = getPos();
  const n = typeof at === "number" ? editor.state.doc.nodeAt(at) : null;
  if (!n || n.type.name !== "board") return;
  let id = n.attrs.blockId as string | null;
  if (!id) {
    id = newBlockId();
    editor.view.dispatch(editor.state.tr.setNodeMarkup(at!, undefined, { ...n.attrs, blockId: id }));
  }
  copyLinkTo(id, shapeId);
}

/** A failed load is retried with backoff (five tries, then only on request). */
export const LOAD_TRIES = 5;
export const loadBackoffS = (fails: number) => Math.min(60, 2 ** fails);
