import * as Y from "yjs";
import { loadCanvas } from "@/features/spaces/canvas/canvas_codec";
import type { Block } from "./artifact_covers";
import { artifactDisplayTitle } from "./artifact_kinds";

function textOf(node: Y.XmlElement | Y.XmlText | Y.XmlHook): string {
  if (node instanceof Y.XmlText)
    return node
      .toDelta()
      .map((part: { insert?: unknown }) => (typeof part.insert === "string" ? part.insert : ""))
      .join("");
  if (node instanceof Y.XmlElement) {
    const label =
      node.getAttribute("label") || node.getAttribute("title") || node.getAttribute("alt");
    return node.toArray().map(textOf).join(" ") || String(label ?? "");
  }
  return "";
}

function blocksOf(node: Y.XmlElement | Y.XmlText | Y.XmlHook): Block[] {
  if (!(node instanceof Y.XmlElement)) return [];
  const name = node.nodeName;
  if (
    /list$/i.test(name) ||
    name === "columns" ||
    name === "column" ||
    name === "toggle" ||
    name === "callout"
  )
    return node.toArray().flatMap(blocksOf);
  const text = textOf(node).replace(/\s+/g, " ").trim();
  return text ? [{ heading: name === "heading", text }] : [];
}

export function canvasPage(name: string, text: string): { title: string; blocks: Block[] } {
  const doc = new Y.Doc();
  try {
    loadCanvas(doc, text);
    const title =
      String(doc.getMap<unknown>("meta").get("title") ?? "").trim() || artifactDisplayTitle(name);
    const blocks = doc.getXmlFragment("content").toArray().flatMap(blocksOf);
    return { title, blocks };
  } finally {
    doc.destroy();
  }
}
