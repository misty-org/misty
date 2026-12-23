import { isMarkdownFile } from "@misty/work/files/file_kinds";

export { isMarkdownFile };

export type EditorViewMode = "edit" | "preview";

const HTML_RE = /\.(?:html?|xhtml)$/i;

export function isHtmlFile(name: string): boolean {
  return HTML_RE.test(name);
}

export function canPreviewFile(name: string): boolean {
  return isMarkdownFile(name) || isHtmlFile(name);
}

export function opensInPreview(name: string): boolean {
  return isMarkdownFile(name);
}
