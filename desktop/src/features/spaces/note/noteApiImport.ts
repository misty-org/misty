import { invoke } from "@tauri-apps/api/core";
import * as Y from "yjs";
import {
  bodyBytes,
  bodyJson,
  errorResponse,
  jsonResponse,
  type NoteApiContext,
} from "./noteApi";

const SERVER_ORIGIN = "canvas-server";

interface Failure {
  status: number;
  code: string;
  message: string;
}

interface Changed {
  update: number[];
  result: unknown;
}

const isFailure = (cause: unknown): cause is Failure =>
  typeof cause === "object" &&
  cause !== null &&
  typeof (cause as Failure).status === "number" &&
  typeof (cause as Failure).code === "string";

async function answer(work: () => Promise<Changed>, ctx: NoteApiContext): Promise<Response> {
  try {
    const { update, result } = await work();
    if (update.length) Y.applyUpdate(ctx.doc, new Uint8Array(update), SERVER_ORIGIN);
    return jsonResponse(result);
  } catch (cause) {
    if (isFailure(cause)) return errorResponse(cause.status, cause.code, cause.message);
    throw cause;
  }
}

const state = (ctx: NoteApiContext) => Array.from(Y.encodeStateAsUpdate(ctx.doc));

const flag = (value: string | null) => value === "1" || value === "true";

const optional = (value: string | null) => (value === null || value === "" ? undefined : value);

const readOnly = (what: string) => errorResponse(403, "FORBIDDEN", `${what} needs the edit role`);

async function importFile(
  url: URL,
  init: RequestInit | undefined,
  ctx: NoteApiContext,
): Promise<Response> {
  if (!ctx.editable) return readOnly("import");
  const params = url.searchParams;
  const dryRun = flag(params.get("dryRun"));
  const page = optional(params.get("page"));
  const bytes = Array.from(await bodyBytes(init));
  return answer(
    () =>
      invoke<Changed>("canvas_server_import", {
        state: dryRun ? [] : state(ctx),
        bytes,
        options: {
          format: params.get("format") ?? "",
          blockId: optional(params.get("blockId")),
          boardId: optional(params.get("boardId")),
          name: optional(params.get("name")),
          types: optional(params.get("types")),
          page:
            page === undefined || !Number.isFinite(Number(page))
              ? undefined
              : Math.max(0, Math.floor(Number(page))),
          dryRun,
        },
      }),
    ctx,
  );
}

async function uploadIcon(
  url: URL,
  init: RequestInit | undefined,
  ctx: NoteApiContext,
): Promise<Response> {
  if (!ctx.editable) return readOnly("adding icons");
  const params = url.searchParams;
  const dryRun = flag(params.get("dryRun"));
  const bytes = Array.from(await bodyBytes(init));
  return answer(
    () =>
      invoke<Changed>("canvas_server_icon_upload", {
        state: dryRun ? [] : state(ctx),
        bytes,
        options: {
          name: optional(params.get("name")),
          keywords: optional(params.get("keywords")),
          replace: optional(params.get("replace")),
          dryRun,
          by: ctx.me.id,
          byName: ctx.me.name,
        },
      }),
    ctx,
  );
}

async function changeIcon(
  id: string,
  init: RequestInit | undefined,
  ctx: NoteApiContext,
): Promise<Response> {
  if (!ctx.editable) return readOnly("changing icons");
  const body = await bodyJson<Record<string, unknown>>(init).catch(() => null);
  if (!body || typeof body !== "object")
    return errorResponse(400, "BAD_INPUT", "The request body must be JSON.");
  return answer(
    () => invoke<Changed>("canvas_server_icon_change", { state: state(ctx), id, body }),
    ctx,
  );
}

async function exportBoard(
  boardId: string,
  format: "drawio" | "mmd",
  url: URL,
  ctx: NoteApiContext,
): Promise<Response> {
  const ids = url.searchParams.get("ids");
  try {
    const out = await invoke<{ text: string; report: unknown; name: string }>(
      "canvas_server_board_export",
      {
        state: state(ctx),
        boardId,
        format,
        ids: ids === null ? null : ids.split(",").filter(Boolean),
      },
    );
    if (url.searchParams.get("report") === "1")
      return jsonResponse({ text: out.text, report: out.report });
    return new Response(out.text, {
      status: 200,
      headers: {
        "Content-Type":
          format === "mmd"
            ? "text/vnd.mermaid; charset=utf-8"
            : "application/vnd.jgraph.mxfile; charset=utf-8",
      },
    });
  } catch (cause) {
    if (isFailure(cause)) return errorResponse(cause.status, cause.code, cause.message);
    throw cause;
  }
}

function route(
  url: URL,
  init: RequestInit | undefined,
  ctx: NoteApiContext,
): Promise<Response> | null {
  const method = (init?.method ?? "GET").toUpperCase();
  const path = url.pathname;
  if (path === "/v1/import" && method === "POST") return importFile(url, init, ctx);
  if (path === "/v1/icons" && method === "POST") return uploadIcon(url, init, ctx);
  const icon = /^\/v1\/icons\/([^/]+)$/.exec(path);
  if (icon && method === "POST") return changeIcon(decodeURIComponent(icon[1]!), init, ctx);
  const board = /^\/v1\/export\/board\/([^/]+)\.(drawio|mmd)$/.exec(path);
  if (board && method === "GET")
    return exportBoard(decodeURIComponent(board[1]!), board[2] as "drawio" | "mmd", url, ctx);
  return null;
}

/** What the note editor asks of Misty itself. It gets null for a request that isn't Misty's. */
export const noteApi = (ctx: NoteApiContext) => (url: URL, init: RequestInit | undefined) =>
  route(url, init, ctx)?.catch((cause: unknown) =>
    errorResponse(
      500,
      "LOCAL_FAILED",
      cause instanceof Error
        ? cause.message
        : typeof cause === "string"
          ? cause
          : "Something went wrong. Try again.",
    ),
  ) ?? null;
