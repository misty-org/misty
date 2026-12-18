import * as Y from "yjs";
import type {
  CanvasBlockText,
  CanvasEdge,
  CanvasIndexEntry,
  CanvasSearchBlock,
  CanvasTarget,
} from "./canvas_index";

function walkXml(
  node: Y.XmlElement | Y.XmlFragment,
  state: {
    edges: CanvasEdge[];
    targets: CanvasTarget[];
    lines: string[];
    blocks: Record<string, CanvasBlockText>;
    searchBlocks: CanvasSearchBlock[];
    section: string;
  },
) {
  for (const child of node.toArray()) {
    if (!(child instanceof Y.XmlElement)) continue;
    const tag = child.nodeName;
    const attrs = child.getAttributes();
    const blockId = typeof attrs.id === "string" ? attrs.id : "";
    const parts: [string, string | null][] = [];

    const collectInline = (el: Y.XmlElement) => {
      for (const item of el.toArray()) {
        if (item instanceof Y.XmlText) {
          const text = item.toString();
          if (text) parts.push([text, null]);
        } else if (item instanceof Y.XmlElement) {
          const innerAttrs = item.getAttributes();
          if (item.nodeName === "canvasLink" || item.nodeName === "canvas_link") {
            const fileId = typeof innerAttrs.fileId === "string" ? innerAttrs.fileId : "";
            const label = typeof innerAttrs.label === "string" ? innerAttrs.label : "";
            const dstBlock = typeof innerAttrs.blockId === "string" ? innerAttrs.blockId : "";
            const dstRow = typeof innerAttrs.rowId === "string" ? innerAttrs.rowId : "";
            if (fileId) {
              state.edges.push({
                srcBlock: blockId,
                dstFile: fileId,
                dstBlock,
                dstRow,
                kind: "link",
              });
            }
            if (label) parts.push([label, fileId || null]);
          } else {
            collectInline(item);
          }
        }
      }
    };

    if (tag === "heading" || tag === "paragraph" || tag === "listItem" || tag === "blockquote") {
      collectInline(child);
      const plain = parts
        .map(([words]) => words)
        .join("")
        .trim();
      if (tag === "heading" && plain) {
        state.section = plain;
        const level = Number(attrs.level) || 1;
        if (blockId) state.targets.push({ id: blockId, kind: "heading", text: plain, level });
      }
      if (plain && state.lines.length < 6) state.lines.push(plain);
      if (blockId && parts.length) {
        state.blocks[blockId] = { parts, section: state.section };
      }
      if (plain) {
        state.searchBlocks.push({
          ...(blockId ? { id: blockId } : {}),
          type: tag,
          path: state.section ? [state.section] : [],
          text: plain,
        });
      }
    } else if (tag === "canvasEmbed" || tag === "canvas_embed") {
      const fileId = typeof attrs.fileId === "string" ? attrs.fileId : "";
      if (fileId) {
        state.edges.push({
          srcBlock: blockId,
          dstFile: fileId,
          dstBlock: typeof attrs.blockId === "string" ? attrs.blockId : "",
          dstRow: typeof attrs.rowId === "string" ? attrs.rowId : "",
          kind: "embed",
        });
      }
    } else {
      walkXml(child, state);
    }
  }
}

export function indexCanvasStateJs(bytes: Uint8Array): CanvasIndexEntry {
  const doc = new Y.Doc();
  try {
    if (bytes.byteLength > 0) Y.applyUpdate(doc, bytes);
    const meta = doc.getMap<unknown>("meta");
    const title = typeof meta.get("title") === "string" ? (meta.get("title") as string) : "";
    const rawAliases = meta.get("aliases");
    const aliases = Array.isArray(rawAliases)
      ? rawAliases.filter((item): item is string => typeof item === "string")
      : [];
    const state = {
      edges: [] as CanvasEdge[],
      targets: [] as CanvasTarget[],
      lines: [] as string[],
      blocks: {} as Record<string, CanvasBlockText>,
      searchBlocks: [] as CanvasSearchBlock[],
      section: "",
    };
    walkXml(doc.getXmlFragment("content"), state);
    return {
      title,
      aliases,
      edges: state.edges,
      targets: state.targets,
      lines: state.lines,
      blocks: state.blocks,
      search: {
        blocks: state.searchBlocks,
        databases: [],
        boards: [],
      },
    };
  } finally {
    doc.destroy();
  }
}
