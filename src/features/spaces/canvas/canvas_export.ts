import { invoke } from "@tauri-apps/api/core";
import { Editor, type JSONContent } from "@tiptap/core";
import { MarkdownManager } from "@tiptap/markdown";
import { Awareness } from "y-protocols/awareness";
import * as Y from "yjs";
import { canvasExtensions, resolveAsset } from "@canvas-engine/pages";
import { readAssetBytes } from "@/features/spaces/api/bundled_assets";
import { saveCanvas } from "./canvas_codec";

const escapeHtml = (text: string) =>
  text.replace(
    /[&<>"]/g,
    (char) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[char]!,
  );

const textOf = (node: JSONContent): string =>
  (node.text ?? "") + (node.content ?? []).map(textOf).join("");

function flatten(node: JSONContent): JSONContent[] {
  const attrs = (node.attrs ?? {}) as Record<string, unknown>;
  const kids = (node.content ?? []).flatMap(flatten);
  const linkPara = (label: string, href: string): JSONContent => ({
    type: "paragraph",
    content: href
      ? [{ type: "text", text: label || href, marks: [{ type: "link", attrs: { href } }] }]
      : [{ type: "text", text: label }],
  });
  switch (node.type) {
    case "callout":
      return [{ type: "blockquote", content: kids }];
    case "toggle":
    case "toggleContent":
    case "columns":
    case "column":
      return kids;
    case "toggleSummary":
      return [{ type: "paragraph", content: node.content ?? [] }];
    case "bookmark":
      return [linkPara(String(attrs.title ?? attrs.url ?? ""), String(attrs.url ?? ""))];
    case "embed":
      return [linkPara(String(attrs.title ?? attrs.url ?? ""), String(attrs.url ?? ""))];
    case "fileAttachment":
      return [linkPara(String(attrs.name ?? "File"), "")];
    case "image":
      return attrs.caption
        ? [{ type: "paragraph", content: [{ type: "text", text: String(attrs.caption) }] }]
        : [];
    case "database":
      return [{ type: "paragraph", content: [{ type: "text", text: "Database" }] }];
    case "board":
      return [{ type: "paragraph", content: [{ type: "text", text: "Whiteboard" }] }];
    case "spreadsheet":
      return [{ type: "paragraph", content: [{ type: "text", text: "Spreadsheet" }] }];
    case "chart":
      return [
        { type: "paragraph", content: [{ type: "text", text: String(attrs.title ?? "Chart") }] },
      ];
    case "mention":
      return [{ type: "text", text: `@${String(attrs.label ?? "")}` }];
    case "dateMention":
      return [{ type: "text", text: String(attrs.date ?? "") }];
    case "canvasLink":
      return [{ type: "text", text: String(attrs.label ?? "Canvas") }];
    default:
      return [{ ...node, ...(node.content ? { content: kids } : {}) }];
  }
}

export function canvasMarkdown(editor: Editor, title: string): string {
  const doc = flatten(editor.getJSON())[0] ?? { type: "doc", content: [] };
  const manager = new MarkdownManager({ extensions: editor.extensionManager.extensions });
  let body = "";
  try {
    body = manager.serialize(doc);
  } catch {
    body = (doc.content ?? []).map(textOf).join("\n\n");
  }
  return `${title ? `# ${title}\n\n` : ""}${body.trim()}\n`;
}

export function canvasHtml(editor: Editor, title: string): string {
  const holder = document.createElement("div");
  holder.innerHTML = editor.getHTML();
  holder
    .querySelectorAll<HTMLImageElement>("img[src]")
    .forEach((image) => image.setAttribute("src", resolveAsset(image.getAttribute("src") ?? "")));
  return `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title></head><body>${title ? `<h1>${escapeHtml(title)}</h1>` : ""}${holder.innerHTML}</body></html>\n`;
}

export function canvasDocJson(editor: Editor | null, doc: Y.Doc): Record<string, unknown> {
  return {
    content: editor ? editor.getJSON() : { type: "doc", content: [] },
    meta: doc.getMap("meta").toJSON(),
    boards: doc.getMap("boards").toJSON(),
    databases: doc.getMap("databases").toJSON(),
    sheets: doc.getMap("sheets").toJSON(),
    comments: doc.getMap("comments").toJSON(),
  };
}

export function downloadBlob(name: string, blob: Blob) {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  anchor.rel = "noopener";
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

export function downloadText(name: string, text: string, mime: string) {
  downloadBlob(name, new Blob([text], { type: mime }));
}

async function collectDocxImages(
  docJson: Record<string, unknown>,
): Promise<Record<string, number[]>> {
  const srcs = new Set<string>();
  const walk = (node: unknown) => {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) {
      for (const item of node) walk(item);
      return;
    }
    const obj = node as Record<string, unknown>;
    if (obj.type === "image" && obj.attrs && typeof obj.attrs === "object") {
      const src = (obj.attrs as Record<string, unknown>).src;
      if (typeof src === "string" && src.trim()) srcs.add(src);
    }
    for (const val of Object.values(obj)) walk(val);
  };
  walk(docJson.content);
  const out: Record<string, number[]> = {};
  for (const src of srcs) {
    try {
      const resolved = resolveAsset(src);
      const bytes = await readAssetBytes(resolved);
      if (bytes) {
        out[src] = bytes;
      }
    } catch {
      // Skip unreachable images rather than failing the whole export.
    }
  }
  return out;
}

export async function exportCanvasDocx(editor: Editor, doc: Y.Doc, title: string): Promise<void> {
  const docJson = canvasDocJson(editor, doc);
  const images = await collectDocxImages(docJson);
  const bytes = await invoke<number[]>("canvas_export_docx", { docJson, images });
  downloadBlob(
    `${title || "Untitled"}.docx`,
    new Blob([new Uint8Array(bytes)], {
      type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    }),
  );
}

export function exportCanvasPdf(): void {
  window.print();
}

export async function exportCanvasOcanvas(doc: Y.Doc, title: string): Promise<void> {
  const name = `${title || "Untitled"}.ocanvas`;
  try {
    const state = Array.from(Y.encodeStateAsUpdate(doc));
    const bytes = await invoke<number[]>("canvas_export_ocanvas", { state });
    downloadBlob(name, new Blob([new Uint8Array(bytes)], { type: "application/zip" }));
  } catch {
    downloadText(name, saveCanvas(doc), "application/json");
  }
}

export function exportCanvasJson(editor: Editor, doc: Y.Doc, title: string): void {
  downloadText(
    `${title || "Untitled"}.json`,
    JSON.stringify(canvasDocJson(editor, doc), null, 2),
    "application/json",
  );
}

export interface DiagramReportItem {
  level: "warn" | "gray" | "ok";
  code: string;
  title: string;
  detail?: string;
  count: number;
  examples?: string[];
}

export interface DiagramReport {
  format: string;
  pages?: string[];
  page?: number;
  counts: {
    shapes: number;
    connectors: number;
    containers?: number;
    images?: number;
    needLook: number;
  };
  items: DiagramReportItem[];
}

export async function exportDiagramOnDevice(
  doc: Y.Doc,
  boardId: string,
  format: "drawio" | "mmd",
  only?: string[],
): Promise<{ text: string; report: DiagramReport }> {
  const docJson = { boards: doc.getMap("boards").toJSON() };
  return await invoke<{ text: string; report: DiagramReport }>("canvas_export_diagram", {
    format,
    docJson,
    boardId,
    only: only && only.length ? only : null,
  });
}

export async function importDiagramOnDevice(
  format: "drawio" | "excalidraw",
  bytes: Uint8Array,
  page = 0,
): Promise<{
  shapes: Record<string, unknown>[];
  pages: string[];
  page: number;
  report: DiagramReport;
}> {
  return await invoke<{
    shapes: Record<string, unknown>[];
    pages: string[];
    page: number;
    report: DiagramReport;
  }>("canvas_import_diagram", {
    format,
    bytes: Array.from(bytes),
    page,
  });
}

export type CanvasExportFormat = "md" | "html" | "ocanvas" | "json" | "docx" | "pdf";

export async function exportCanvasAs(
  format: CanvasExportFormat,
  doc: Y.Doc,
  title: string,
): Promise<void> {
  if (format === "pdf") return exportCanvasPdf();
  if (format === "ocanvas") return await exportCanvasOcanvas(doc, title);
  const copy = new Y.Doc();
  Y.applyUpdate(copy, Y.encodeStateAsUpdate(doc));
  const reader = { id: "export", name: "Export", color: "" };
  const editor = new Editor({
    extensions: canvasExtensions({
      doc: copy,
      awareness: new Awareness(copy),
      role: "view",
      me: reader,
    }),
    editable: false,
  });
  try {
    const name = title || "Untitled";
    if (format === "md") {
      try {
        const md = await invoke<string>("canvas_export_markdown", {
          docJson: canvasDocJson(editor, doc),
        });
        return downloadText(`${name}.md`, md, "text/markdown");
      } catch {
        return downloadText(`${name}.md`, canvasMarkdown(editor, title), "text/markdown");
      }
    }
    if (format === "html")
      return downloadText(`${name}.html`, canvasHtml(editor, title), "text/html");
    if (format === "json") return exportCanvasJson(editor, doc, title);
    return await exportCanvasDocx(editor, doc, title);
  } finally {
    editor.destroy();
    copy.destroy();
  }
}
