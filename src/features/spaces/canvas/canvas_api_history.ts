import { invoke } from "@tauri-apps/api/core";
import * as Y from "yjs";
import { usePersonalAgentsStore } from "@/features/agents";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import type { ArtifactVersion } from "@/features/spaces/artifacts/artifact_types";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import {
  bodyJson,
  errorResponse,
  jsonResponse,
  type CanvasApiContext,
  type CanvasApiRoute,
} from "./canvas_api";
import { canvasCodec, loadCanvas, saveCanvas } from "./canvas_codec";

interface VersionName {
  name: string;
  at: number;
  by: string;
  kind: "named" | "restore";
}

interface HeldRestore {
  restoreId: string;
  manager: Y.UndoManager;
  until: number;
}

class HistoryFailure extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

const NAMES = "versionNames";
const NAME_ORIGIN = "history";
const PAGE = 50;
const UNDO_MS = 30_000;
const KEPT_STATES = 16;
const SCOPE = [
  "meta",
  "databases",
  "boards",
  "comments",
  "assets",
  "people",
  "ext",
  "automations",
  "sheets",
] as const;

const held = new WeakMap<Y.Doc, HeldRestore>();
const states = new Map<string, Uint8Array>();

const gone = () => new HistoryFailure(404, "VERSION_GONE", "this version is no longer kept");
const forbidden = () =>
  new HistoryFailure(403, "FORBIDDEN", "you can't change this canvas's history");

function readNames(doc: Y.Doc): Map<number, VersionName> {
  const out = new Map<number, VersionName>();
  doc.getMap<unknown>(NAMES).forEach((value, key) => {
    const version = Number(key);
    if (!Number.isFinite(version) || !value || typeof value !== "object") return;
    const record = value as Partial<VersionName>;
    if (typeof record.name !== "string" || !record.name.trim()) return;
    out.set(version, {
      name: record.name.trim(),
      at: Number(record.at ?? 0),
      by: String(record.by ?? ""),
      kind: record.kind === "restore" ? "restore" : "named",
    });
  });
  return out;
}

function writeName(doc: Y.Doc, version: number, name: VersionName) {
  doc.transact(() => doc.getMap<unknown>(NAMES).set(String(version), name), NAME_ORIGIN);
}

async function authorsOf(spaceId: string) {
  const store = useSpacesStore.getState();
  if (!store.membersBySpace[spaceId]) await store.loadMembers(spaceId).catch(() => undefined);
  const members = useSpacesStore.getState().membersBySpace[spaceId] ?? [];
  const agents = usePersonalAgentsStore
    .getState()
    .agents.filter((agent) => agent.space_id === spaceId);
  return (version: ArtifactVersion): string[] => {
    if (version.saved_by_agent_id)
      return [agents.find((agent) => agent.id === version.saved_by_agent_id)?.name ?? "An agent"];
    if (version.saved_by_user_id)
      return [
        members.some((member) => member.user_id === version.saved_by_user_id)
          ? version.saved_by_user_id
          : "Someone",
      ];
    return [];
  };
}

async function listVersions(url: URL, ctx: CanvasApiContext) {
  const artifact = ctx.artifact();
  const [all, authors] = await Promise.all([
    artifactsAPI.versions(ctx.spaceId, artifact.id),
    authorsOf(ctx.spaceId),
  ]);
  const sorted = [...all].sort((a, b) => b.version - a.version);
  const start = Math.max(0, Math.floor(Number(url.searchParams.get("cursor") ?? 0)) || 0);
  const names = readNames(ctx.doc);
  const versions = sorted.slice(start, start + PAGE).map((version) => {
    const named = names.get(version.version);
    return {
      version: String(version.version),
      at: version.created_at,
      authors: authors(version),
      kind: named?.kind ?? "auto",
      ...(named ? { name: named.name } : {}),
      size: version.size,
      source: "host",
      latest: version.version === artifact.current_version,
    };
  });
  return jsonResponse({
    source: "host",
    versions,
    ...(start + PAGE < sorted.length ? { next: String(start + PAGE) } : {}),
    hostName: "Misty",
  });
}

async function versionState(ctx: CanvasApiContext, id: string): Promise<Uint8Array> {
  if (id === "current") return Y.encodeStateAsUpdate(ctx.doc);
  const version = Number(id);
  if (!Number.isInteger(version) || version <= 0) throw gone();
  const artifactId = ctx.artifact().id;
  const key = `${artifactId}:${version}`;
  const kept = states.get(key);
  if (kept) {
    states.delete(key);
    states.set(key, kept);
    return kept;
  }
  let text: string;
  try {
    text = await (await artifactsAPI.content(ctx.spaceId, artifactId, version)).text();
  } catch {
    throw gone();
  }
  const doc = new Y.Doc();
  try {
    loadCanvas(doc, text);
  } catch {
    doc.destroy();
    throw new HistoryFailure(422, "VERSION_INVALID", "this version can't be read");
  }
  const state = Y.encodeStateAsUpdate(doc);
  doc.destroy();
  states.set(key, state);
  while (states.size > KEPT_STATES) states.delete(states.keys().next().value as string);
  return state;
}

async function versionBytes(ctx: CanvasApiContext, id: string) {
  const state = await versionState(ctx, id);
  return new Response(new Uint8Array(state), {
    status: 200,
    headers: { "Content-Type": "application/octet-stream" },
  });
}

async function diffVersions(url: URL, ctx: CanvasApiContext) {
  const from = url.searchParams.get("from") ?? "";
  const to = url.searchParams.get("to") || "current";
  const [before, after] = await Promise.all([versionState(ctx, from), versionState(ctx, to)]);
  const out = await invoke<unknown>("canvas_history_diff", {
    from: Array.from(before),
    to: Array.from(after),
  });
  if (out === null || out === undefined)
    throw new HistoryFailure(422, "DIFF_TOO_LARGE", "these versions differ too much to compare");
  return jsonResponse(out);
}

async function saveNow(ctx: CanvasApiContext, text = saveCanvas(ctx.doc)): Promise<number> {
  const saved = await artifactsAPI.saveVersion(
    ctx.spaceId,
    ctx.artifact().id,
    new Blob([text], { type: canvasCodec.mime }),
  );
  announceArtifact(saved);
  return saved.current_version;
}

async function saveIfChanged(ctx: CanvasApiContext) {
  const now = saveCanvas(ctx.doc);
  const last = await artifactsAPI
    .content(ctx.spaceId, ctx.artifact().id)
    .then((blob) => blob.text())
    .catch(() => null);
  if (last !== now) await saveNow(ctx, now);
}

async function nameCurrent(init: RequestInit | undefined, ctx: CanvasApiContext) {
  if (!ctx.editable) throw forbidden();
  const body = await bodyJson<{ name?: unknown }>(init).catch(() => ({}) as { name?: unknown });
  const name = typeof body.name === "string" ? body.name.trim() : "";
  if (!name || [...name].length > 120)
    throw new HistoryFailure(400, "NAME_INVALID", "a name is 1 to 120 characters");
  const version = await saveNow(ctx);
  writeName(ctx.doc, version, { name, at: Date.now(), by: ctx.me.id, kind: "named" });
  return jsonResponse({ name, version: String(version) });
}

function dropHeld(doc: Y.Doc) {
  held.get(doc)?.manager.destroy();
  held.delete(doc);
}

async function restoreVersion(id: string, init: RequestInit | undefined, ctx: CanvasApiContext) {
  if (!ctx.editable) throw forbidden();
  const body = await bodyJson<{ label?: unknown }>(init).catch(() => ({}) as { label?: unknown });
  const label =
    (typeof body.label === "string" ? [...body.label.trim()].slice(0, 100).join("") : "") || id;
  const name = [...`Restored from ${label}`].slice(0, 120).join("");
  const target = await versionState(ctx, id);
  await saveIfChanged(ctx);
  const update = new Uint8Array(
    await invoke<number[]>("canvas_history_restore", {
      live: Array.from(Y.encodeStateAsUpdate(ctx.doc)),
      target: Array.from(target),
    }),
  );
  const doc = ctx.doc;
  const restoreId = crypto.randomUUID();
  const origin = `restore:${restoreId}`;
  dropHeld(doc);
  const manager = new Y.UndoManager(
    [doc.getXmlFragment("content"), ...SCOPE.map((root) => doc.getMap<unknown>(root))],
    {
      trackedOrigins: new Set([origin]),
      captureTimeout: 0,
    },
  );
  let changed = false;
  const watch = (transaction: Y.Transaction) => {
    if (transaction.origin === origin && transaction.changed.size > 0) changed = true;
  };
  doc.on("afterTransaction", watch);
  try {
    Y.applyUpdate(doc, update, origin);
  } finally {
    doc.off("afterTransaction", watch);
  }
  held.set(doc, { restoreId, manager, until: Date.now() + UNDO_MS });
  const version = await saveNow(ctx);
  writeName(doc, version, { name, at: Date.now(), by: ctx.me.id, kind: "restore" });
  return jsonResponse({ restoreId, name, version: String(version), changed });
}

function undoRestore(url: URL, ctx: CanvasApiContext) {
  if (!ctx.editable) throw forbidden();
  const restoreId = url.searchParams.get("restoreId") ?? "";
  const restore = held.get(ctx.doc);
  if (!restore || restore.restoreId !== restoreId)
    throw new HistoryFailure(409, "NOTHING_TO_UNDO", "this restore can no longer be undone");
  held.delete(ctx.doc);
  if (Date.now() > restore.until) {
    restore.manager.destroy();
    throw new HistoryFailure(409, "UNDO_EXPIRED", "the time to undo this restore has passed");
  }
  while (restore.manager.undoStack.length > 0) restore.manager.undo();
  restore.manager.destroy();
  return jsonResponse({ undone: true });
}

async function answer(
  url: URL,
  init: RequestInit | undefined,
  ctx: CanvasApiContext,
  rest: string[],
): Promise<Response> {
  const method = (init?.method ?? "GET").toUpperCase();
  try {
    if (method === "GET") {
      if (rest.length === 0) return await listVersions(url, ctx);
      if (rest.length === 1 && rest[0] === "diff") return await diffVersions(url, ctx);
      if (rest.length === 1) return await versionBytes(ctx, rest[0]!);
    }
    if (method === "POST") {
      if (rest.length === 1 && rest[0] === "name") return await nameCurrent(init, ctx);
      if (rest.length === 2 && rest[0] === "restore" && rest[1] === "undo")
        return undoRestore(url, ctx);
      if (rest.length === 2 && rest[1] === "restore")
        return await restoreVersion(rest[0]!, init, ctx);
    }
    return errorResponse(404, "NOT_FOUND", "not found");
  } catch (cause) {
    if (cause instanceof HistoryFailure)
      return errorResponse(cause.status, cause.code, cause.message);
    throw cause;
  }
}

export const handleHistory: CanvasApiRoute = (url, init, ctx) => {
  const parts = url.pathname.split("/").filter(Boolean);
  if (parts[0] !== "v1" || parts[1] !== "history") return null;
  return answer(
    url,
    init,
    ctx,
    parts.slice(2).map((part) => decodeURIComponent(part)),
  );
};
