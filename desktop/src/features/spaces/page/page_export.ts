import { invoke } from "@tauri-apps/api/core";
import { Editor, type JSONContent } from "@tiptap/core";
import { Table } from "@tiptap/extension-table";
import { MarkdownManager } from "@tiptap/markdown";
import { Awareness } from "y-protocols/awareness";
import * as Y from "yjs";
import {
  canvasExtensions,
  pageJSON,
  pageToCanvas,
  resolveAsset,
  type PageNames,
} from "@misty/ui/page/engine";
import { readAssetBytes } from "@/features/spaces/api/bundled_assets";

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
      return [{ type: "text", text: String(attrs.label || "Page") }];
    default:
      return [{ ...node, ...(node.content ? { content: kids } : {}) }];
  }
}

export function pageMarkdown(editor: Editor, title: string): string {
  const doc = flatten(editor.getJSON())[0] ?? { type: "doc", content: [] };
  // The page's own table has no Markdown; Tiptap's does, and holds the same rows.
  const own = editor.extensionManager.extensions.filter((extension) => extension.name !== "table");
  const manager = new MarkdownManager({ extensions: [...own, Table] });
  let body = "";
  try {
    body = manager.serialize(doc);
  } catch {
    body = (doc.content ?? []).map(textOf).join("\n\n");
  }
  return `${title ? `# ${title}\n\n` : ""}${body.trim()}\n`;
}

function pageHtml(editor: Editor, title: string): string {
  const holder = document.createElement("div");
  holder.innerHTML = editor.getHTML();
  holder
    .querySelectorAll<HTMLImageElement>("img[src]")
    .forEach((image) => image.setAttribute("src", resolveAsset(image.getAttribute("src") ?? "")));
  return `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(title)}</title></head><body>${title ? `<h1>${escapeHtml(title)}</h1>` : ""}${holder.innerHTML}</body></html>\n`;
}

function pageDocJson(editor: Editor, doc: Y.Doc): Record<string, unknown> {
  return {
    content: editor.getJSON(),
    meta: doc.getMap("meta").toJSON(),
    boards: doc.getMap("boards").toJSON(),
    databases: doc.getMap("databases").toJSON(),
    sheets: doc.getMap("sheets").toJSON(),
    comments: doc.getMap("comments").toJSON(),
  };
}

function downloadBlob(name: string, blob: Blob) {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  anchor.rel = "noopener";
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

function downloadText(name: string, text: string, mime: string) {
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

async function exportPageDocx(editor: Editor, doc: Y.Doc, title: string): Promise<void> {
  const docJson = pageDocJson(editor, doc);
  const images = await collectDocxImages(docJson);
  const bytes = await invoke<number[]>("canvas_export_docx", { docJson, images });
  downloadBlob(
    `${title || "Untitled"}.docx`,
    new Blob([new Uint8Array(bytes)], {
      type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    }),
  );
}

function exportPagePdf(): void {
  window.print();
}

/** The page in an editor nobody sees, as the blocks the exports know. */
export function withPageBlocks<T>(doc: Y.Doc, names: PageNames, use: (editor: Editor) => T): T {
  const holder = new Y.Doc();
  const editor = new Editor({
    extensions: canvasExtensions({
      doc: holder,
      awareness: new Awareness(holder),
      role: "view",
      me: { id: "export", name: "Export", color: "" },
    }),
    editable: false,
  });
  const close = () => {
    editor.destroy();
    holder.destroy();
  };
  try {
    editor.commands.setContent(pageToCanvas(pageJSON(doc), names), { emitUpdate: false });
    const out = use(editor);
    if (out instanceof Promise) return out.finally(close) as T;
    close();
    return out;
  } catch (cause) {
    close();
    throw cause;
  }
}

export type PageExportFormat = "md" | "html" | "docx" | "pdf";

export async function exportPageAs(
  format: PageExportFormat,
  doc: Y.Doc,
  title: string,
  names: PageNames,
): Promise<void> {
  if (format === "pdf") return exportPagePdf();
  const name = title || "Untitled";
  await withPageBlocks(doc, names, async (editor) => {
    if (format === "md") {
      const own = await invoke<string>("canvas_export_markdown", {
        docJson: pageDocJson(editor, doc),
      }).catch(() => pageMarkdown(editor, title));
      return downloadText(`${name}.md`, own, "text/markdown");
    }
    if (format === "html")
      return downloadText(`${name}.html`, pageHtml(editor, title), "text/html");
    return await exportPageDocx(editor, doc, title);
  });
}
