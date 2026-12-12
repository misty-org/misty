import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomTitle } from "@/features/spaces/rooms/RoomBar";
import {
  bodyJson,
  errorResponse,
  jsonResponse,
  type CanvasApiContext,
  type CanvasApiRoute,
} from "./canvas_api";
import {
  spaceIndex,
  type CanvasEdge,
  type CanvasIndexEntry,
  type CanvasTarget,
  type IndexedCanvas,
} from "./canvas_index";

const PAGE = 20;
const EXCERPT_MOST = 240;
const MOST_RESOLVE = 100;
const MOST_ID = 1024;
const MOST_BLOCK_ID = 128;
const MOST_QUERY = 200;
const ROWS_PER_DATABASE = 20;
const LOCAL_MOST = 200;
const FULL_MOST = 2000;
const HITS_PER_CANVAS = 5;
const SNIPPET_MOST = 200;
const KINDS = new Set(["link", "embed", "relation"]);

const titleOf = (artifact: Artifact) => roomTitle(artifact.name);

function offsetOf(cursor: string | null): number | null {
  if (!cursor) return 0;
  const match = /^o(\d{1,7})$/.exec(cursor);
  return match ? Number(match[1]) : null;
}

const indexOf = (ctx: CanvasApiContext) =>
  spaceIndex(ctx.spaceId, { id: ctx.artifact().id, doc: ctx.doc });

function excerpt(entry: CanvasIndexEntry, block: string, target: string, title: string) {
  const text = entry.blocks[block];
  if (!text || !text.parts.length) return null;
  const at = text.parts.findIndex(([, file]) => file === target);
  const join = (parts: [string, string | null][]) => parts.map(([words]) => words).join("");
  let before = at >= 0 ? join(text.parts.slice(0, at)) : join(text.parts);
  let after = at >= 0 ? join(text.parts.slice(at + 1)) : "";
  const link = at >= 0 ? title : "";
  const budget = Math.max(0, EXCERPT_MOST - [...link].length);
  const half = Math.floor(budget / 2);
  const nb = [...before].length;
  const na = [...after].length;
  const [keepBefore, keepAfter] =
    nb + na <= budget
      ? [nb, na]
      : nb <= half
        ? [nb, budget - nb]
        : na <= half
          ? [budget - na, na]
          : [half, budget - half];
  if (keepBefore < nb)
    before = [...before]
      .slice(nb - keepBefore)
      .join("")
      .trimStart();
  if (keepAfter < na) after = [...after].slice(0, keepAfter).join("").trimEnd();
  return { excerpt: { before, link, after }, section: text.section || null };
}

async function backlinks(url: URL, ctx: CanvasApiContext): Promise<Response> {
  const block = url.searchParams.get("block") || null;
  const kind = url.searchParams.get("kind") || null;
  if (kind && kind !== "all" && !KINDS.has(kind))
    return errorResponse(400, "BAD_INPUT", "kind is link, embed, relation or all");
  if (block && block.length > MOST_BLOCK_ID)
    return errorResponse(400, "BAD_INPUT", "block is at most 128 bytes");
  const offset = offsetOf(url.searchParams.get("cursor"));
  if (offset === null) return errorResponse(400, "BAD_INPUT", "cursor is not one this answered");
  const self = ctx.artifact();
  const title = titleOf(self);
  const { canvases } = await indexOf(ctx);
  const sources = canvases
    .flatMap(({ artifact, entry }) =>
      artifact.id !== self.id && entry
        ? [{ artifact, entry, edges: entry.edges.filter((edge) => edge.dstFile === self.id) }]
        : [],
    )
    .filter((source) => source.edges.length > 0)
    .sort((a, b) => Date.parse(b.artifact.updated_at) - Date.parse(a.artifact.updated_at));
  const blocks: Record<string, number> = {};
  for (const source of sources) {
    const seen = new Set<string>();
    for (const edge of source.edges)
      if (edge.dstBlock && !seen.has(edge.dstBlock)) {
        seen.add(edge.dstBlock);
        blocks[edge.dstBlock] = (blocks[edge.dstBlock] ?? 0) + 1;
      }
  }
  const matches = (edge: CanvasEdge) =>
    (!block || edge.dstBlock === block) && (!kind || kind === "all" || edge.kind === kind);
  const listed = sources.filter((source) => source.edges.some(matches));
  const page = listed.slice(offset, offset + PAGE);
  const items = page.map(({ artifact, entry, edges }) => {
    const seen = new Set<string>();
    const refs = [];
    for (const edge of edges.filter(matches)) {
      const key = `${edge.srcBlock}\u0000${edge.dstBlock}\u0000${edge.dstRow}\u0000${edge.kind}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const found = excerpt(entry, edge.srcBlock, self.id, title);
      refs.push({
        block: edge.srcBlock,
        toBlock: edge.dstBlock || null,
        toRow: edge.dstRow || null,
        kind: edge.kind,
        section: found?.section ?? null,
        excerpt: found?.excerpt ?? null,
      });
    }
    return {
      fileId: artifact.id,
      title: titleOf(artifact),
      path: null,
      updatedAt: artifact.updated_at,
      updatedBy: null,
      savedAt: Date.parse(artifact.updated_at) || null,
      refs,
    };
  });
  const next = offset + page.length < listed.length ? `o${offset + page.length}` : null;
  return jsonResponse({ fileId: self.id, items, total: listed.length, blocks, next });
}

function findCanvas(canvases: IndexedCanvas[], fileId: string) {
  return canvases.find((canvas) => canvas.artifact.id === fileId) ?? null;
}

async function resolve(init: RequestInit | undefined, ctx: CanvasApiContext): Promise<Response> {
  const body = await bodyJson<{ targets?: { fileId?: unknown; blockId?: unknown }[] }>(init);
  const targets = Array.isArray(body.targets) ? body.targets : [];
  if (targets.length > MOST_RESOLVE) return errorResponse(400, "BAD_INPUT", "at most 100 targets");
  if (
    targets.some(
      (target) =>
        typeof target.fileId !== "string" || !target.fileId || target.fileId.length > MOST_ID,
    )
  )
    return errorResponse(400, "BAD_INPUT", "fileId must be 1-1024 bytes");
  const { canvases } = await indexOf(ctx);
  const items = targets.map((target) => {
    const fileId = target.fileId as string;
    const blockId = typeof target.blockId === "string" && target.blockId ? target.blockId : null;
    const canvas = findCanvas(canvases, fileId);
    if (!canvas) return { fileId, blockId, state: "none" };
    const item: Record<string, unknown> = {
      fileId,
      blockId,
      state: "ok",
      title: titleOf(canvas.artifact),
      path: null,
    };
    if (blockId && canvas.entry) {
      const found = canvas.entry.targets.find((t) => t.id === blockId);
      if (found) item.block = found.text;
      else item.state = "missing";
    }
    return item;
  });
  return jsonResponse({ items });
}

function pickerTargets(all: CanvasTarget[]): CanvasTarget[] {
  const rows = new Map<string, number>();
  return all
    .filter((target) => {
      if (target.kind !== "row" || !target.db) return true;
      const count = rows.get(target.db) ?? 0;
      rows.set(target.db, count + 1);
      return count < ROWS_PER_DATABASE;
    })
    .slice(0, 300);
}

async function targets(url: URL, ctx: CanvasApiContext): Promise<Response> {
  const fileId = url.searchParams.get("fileId") ?? "";
  const { canvases } = await indexOf(ctx);
  const canvas = findCanvas(canvases, fileId);
  if (!canvas) return errorResponse(403, "ROLE_FORBIDDEN", "no access to this file");
  if (!canvas.entry) return errorResponse(502, "HOST_ERROR", "the canvas could not be read");
  return jsonResponse({
    fileId,
    title: titleOf(canvas.artifact),
    path: null,
    items: pickerTargets(canvas.entry.targets),
  });
}

async function preview(url: URL, ctx: CanvasApiContext): Promise<Response> {
  const fileId = url.searchParams.get("fileId") ?? "";
  const block = url.searchParams.get("block") || null;
  const { canvases } = await indexOf(ctx);
  const canvas = findCanvas(canvases, fileId);
  if (!canvas) return jsonResponse({ fileId, state: "none" });
  const entry = canvas.entry;
  let state = "ok";
  let blockText: string | null = null;
  let lines: string[] = [];
  if (entry && block) {
    const found = entry.targets.find((t) => t.id === block);
    if (found) {
      blockText = found.text;
      const own = entry.search.blocks.find((b) => b.id === block)?.text.trim() ?? "";
      if (own && own !== found.text) lines = [[...own].slice(0, 300).join("")];
    } else {
      state = "missing";
      lines = entry.lines.slice(0, 3);
    }
  } else if (entry) lines = entry.lines.slice(0, 4);
  return jsonResponse({
    fileId,
    state,
    title: titleOf(canvas.artifact),
    path: null,
    updatedAt: canvas.artifact.updated_at,
    updatedBy: null,
    block: blockText,
    lines,
  });
}

function snippetAround(text: string, words: string[]): string {
  const lower = text.toLowerCase();
  const at = Math.max(
    0,
    Math.min(...words.map((word) => lower.indexOf(word)).filter((i) => i >= 0)),
  );
  const chars = [...text];
  if (chars.length <= SNIPPET_MOST) return text;
  const start = Math.max(0, Math.min(at - 60, chars.length - SNIPPET_MOST));
  return chars
    .slice(start, start + SNIPPET_MOST)
    .join("")
    .trim();
}

interface Hit {
  fileId: string;
  title: string;
  blockId?: string;
  snippet: string;
  updatedAt: string;
}

function hitsIn(canvas: IndexedCanvas, words: string[]): { hits: Hit[]; titled: boolean } {
  const title = titleOf(canvas.artifact);
  const has = (text: string) => {
    const lower = text.toLowerCase();
    return words.every((word) => lower.includes(word));
  };
  const base = { fileId: canvas.artifact.id, title, updatedAt: canvas.artifact.updated_at };
  const entry = canvas.entry;
  const names = [title, ...(entry?.aliases ?? [])];
  const titled = names.some(has);
  const hits: Hit[] = [];
  if (titled) hits.push({ ...base, snippet: entry?.lines[0] ?? "" });
  if (entry) {
    for (const block of entry.search.blocks) {
      if (hits.length >= HITS_PER_CANVAS) break;
      if (!has(block.text)) continue;
      hits.push({
        ...base,
        ...(block.id ? { blockId: block.id } : {}),
        snippet: snippetAround(block.text, words),
      });
    }
    for (const database of entry.search.databases) {
      if (hits.length >= HITS_PER_CANVAS) break;
      if (has(database.title))
        hits.push({ ...base, blockId: database.id, snippet: database.title });
      for (const row of database.rows) {
        if (hits.length >= HITS_PER_CANVAS) break;
        if (has(row.text))
          hits.push({ ...base, blockId: database.id, snippet: snippetAround(row.text, words) });
      }
    }
    for (const board of entry.search.boards) {
      if (hits.length >= HITS_PER_CANVAS) break;
      const text = board.text.find(has);
      if (text) hits.push({ ...base, blockId: board.id, snippet: snippetAround(text, words) });
    }
  }
  return { hits, titled };
}

async function search(url: URL, ctx: CanvasApiContext): Promise<Response> {
  const q = (url.searchParams.get("q") ?? "").trim();
  if (!q) return errorResponse(400, "BAD_INPUT", "q is required");
  if (q.length > MOST_QUERY) return errorResponse(400, "BAD_INPUT", "q is limited to 200 bytes");
  const limit = Math.min(50, Math.max(1, Number(url.searchParams.get("limit")) || 20));
  const offset = offsetOf(url.searchParams.get("cursor"));
  if (offset === null) return errorResponse(400, "BAD_INPUT", "cursor is not one this answered");
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const { canvases, partial } = await indexOf(ctx);
  const found = canvases
    .map((canvas) => ({ canvas, ...hitsIn(canvas, words) }))
    .filter((result) => result.hits.length > 0)
    .sort(
      (a, b) =>
        Number(b.titled) - Number(a.titled) ||
        b.hits.length - a.hits.length ||
        Date.parse(b.canvas.artifact.updated_at) - Date.parse(a.canvas.artifact.updated_at),
    );
  const all = found.flatMap((result) => result.hits);
  const items = all.slice(offset, offset + limit);
  const next = offset + items.length < all.length ? `o${offset + items.length}` : null;
  return jsonResponse({ items, scopes: [], partial, next });
}

interface GraphEdge {
  from: string;
  to: string;
  kind: string;
  blocks: Set<string>;
}

async function graph(url: URL, ctx: CanvasApiContext): Promise<Response> {
  const rootParam = url.searchParams.get("root");
  const root = rootParam === "none" ? null : rootParam || ctx.artifact().id;
  const depth = Number(url.searchParams.get("depth") ?? 1);
  if (![1, 2, 3].includes(depth)) return errorResponse(400, "BAD_INPUT", "depth is 1, 2 or 3");
  const kindsParam = url.searchParams.get("kinds");
  const kinds = new Set(kindsParam ? kindsParam.split(",").map((k) => k.trim()) : KINDS);
  if ([...kinds].some((kind) => !KINDS.has(kind)))
    return errorResponse(400, "BAD_INPUT", "kinds takes link, embed, relation");
  const withBlocks = url.searchParams.get("blocks") === "true";
  const most = root ? LOCAL_MOST : FULL_MOST;
  const limit = Number(url.searchParams.get("limit") ?? most);
  if (!Number.isInteger(limit) || limit < 1 || limit > (root ? 500 : FULL_MOST))
    return errorResponse(
      400,
      "BAD_INPUT",
      root ? "limit is 1-500 for a local graph" : "limit is 1-2000 for the full graph",
    );

  const { canvases } = await indexOf(ctx);
  const byId = new Map(canvases.map((canvas) => [canvas.artifact.id, canvas]));
  if (root && !byId.has(root))
    return errorResponse(403, "ROLE_FORBIDDEN", "no access to this file");
  const rows: (CanvasEdge & { from: string })[] = [];
  for (const canvas of canvases)
    for (const edge of canvas.entry?.edges ?? []) {
      if (!kinds.has(edge.kind) || edge.dstFile === canvas.artifact.id || !byId.has(edge.dstFile))
        continue;
      rows.push({ ...edge, from: canvas.artifact.id });
    }

  let nodes: string[];
  let truncated = false;
  if (root) {
    nodes = [root];
    const kept = new Set(nodes);
    let frontier = new Set([root]);
    for (let level = 0; level < depth && frontier.size && !truncated; level += 1) {
      const next = new Set<string>();
      for (const edge of rows) {
        const pairs: [string, string][] = [
          [edge.from, edge.dstFile],
          [edge.dstFile, edge.from],
        ];
        for (const [here, there] of pairs)
          if (frontier.has(here) && !kept.has(there)) {
            if (nodes.length >= limit) {
              truncated = true;
              break;
            }
            kept.add(there);
            nodes.push(there);
            next.add(there);
          }
        if (truncated) break;
      }
      frontier = next;
    }
  } else {
    const degree = new Map<string, number>();
    for (const edge of rows) {
      degree.set(edge.from, (degree.get(edge.from) ?? 0) + 1);
      degree.set(edge.dstFile, (degree.get(edge.dstFile) ?? 0) + 1);
    }
    const ordered = canvases
      .map((canvas) => canvas.artifact.id)
      .sort((a, b) => (degree.get(b) ?? 0) - (degree.get(a) ?? 0) || a.localeCompare(b));
    truncated = ordered.length > limit;
    nodes = ordered.slice(0, limit);
  }

  const kept = new Set(nodes);
  const edges = new Map<string, GraphEdge>();
  for (const edge of rows) {
    if (!kept.has(edge.from) || !kept.has(edge.dstFile)) continue;
    const key = `${edge.from}\u0000${edge.dstFile}\u0000${edge.kind}`;
    const found = edges.get(key) ?? {
      from: edge.from,
      to: edge.dstFile,
      kind: edge.kind,
      blocks: new Set<string>(),
    };
    if (edge.dstBlock) found.blocks.add(edge.dstBlock);
    edges.set(key, found);
  }
  const degreeIn = new Map<string, number>();
  const degreeOut = new Map<string, number>();
  for (const edge of edges.values()) {
    degreeOut.set(edge.from, (degreeOut.get(edge.from) ?? 0) + 1);
    degreeIn.set(edge.to, (degreeIn.get(edge.to) ?? 0) + 1);
  }
  const nodeList: Record<string, unknown>[] = nodes.flatMap((id) => {
    const artifact = byId.get(id)?.artifact;
    if (!artifact) return [];
    return {
      id,
      kind: "canvas",
      fileId: id,
      title: titleOf(artifact),
      path: null,
      space: null,
      updatedAt: artifact.updated_at,
      in: degreeIn.get(id) ?? 0,
      out: degreeOut.get(id) ?? 0,
    };
  });
  const edgeList: { from: string; to: string; kind: string }[] = [];
  const blockNodes = new Map<string, { fileId: string; blockId: string; count: number }>();
  for (const edge of edges.values()) {
    if (withBlocks && edge.blocks.size) {
      for (const blockId of edge.blocks) {
        const id = `${edge.to}#${blockId}`;
        const found = blockNodes.get(id) ?? { fileId: edge.to, blockId, count: 0 };
        found.count += 1;
        blockNodes.set(id, found);
        edgeList.push({ from: edge.from, to: id, kind: edge.kind });
      }
    } else edgeList.push({ from: edge.from, to: edge.to, kind: edge.kind });
  }
  for (const [id, node] of blockNodes) {
    const canvas = byId.get(node.fileId);
    if (!canvas) continue;
    const text =
      canvas.entry?.blocks[node.blockId]?.parts
        .map(([words]) => words)
        .join("")
        .trim() ||
      canvas.entry?.targets.find((t) => t.id === node.blockId)?.text ||
      "";
    nodeList.push({
      id,
      kind: "block",
      fileId: node.fileId,
      blockId: node.blockId,
      title: text ? [...text].slice(0, 120).join("") : null,
      path: null,
      space: null,
      updatedAt: canvas.artifact.updated_at,
      in: node.count,
      out: 0,
    });
    edgeList.push({ from: id, to: node.fileId, kind: "in" });
  }
  return jsonResponse({
    nodes: nodeList,
    edges: edgeList,
    truncated,
    ...(!root && !truncated ? { total: nodes.length } : {}),
  });
}

export const handleLinks: CanvasApiRoute = (url, init, ctx) => {
  const method = (init?.method ?? "GET").toUpperCase();
  switch (url.pathname) {
    case "/v1/backlinks":
      return method === "GET" ? backlinks(url, ctx) : null;
    case "/v1/backlinks/mentions":
      return method === "GET"
        ? Promise.resolve(jsonResponse({ available: false, items: [] }))
        : null;
    case "/v1/backlinks/link":
    case "/v1/backlinks/unlink":
      return Promise.resolve(
        errorResponse(404, "NOT_FOUND", "Linking mentions isn't available here."),
      );
    case "/v1/links/resolve":
      return method === "POST" ? resolve(init, ctx) : null;
    case "/v1/links/targets":
      return method === "GET" ? targets(url, ctx) : null;
    case "/v1/links/preview":
      return method === "GET" ? preview(url, ctx) : null;
    case "/v1/search":
      return method === "GET" ? search(url, ctx) : null;
    case "/v1/graph":
      return method === "GET" ? graph(url, ctx) : null;
    default:
      return null;
  }
};
