import { createPort } from "@shared/lib/seams";
import type * as Y from "yjs";
import type { Artifact } from "@features/spaces/artifacts/artifactTypes";
import type { NoteExportFormat } from "./noteExport";

/** The routes this app answers itself. They load with the note editor, never at startup. */
export const noteNativeRoutesPort = createPort<() => Promise<NoteApiRoute[]>>("noteNativeRoutes");

let routes: NoteApiRoute[] = [];

export async function loadNoteRoutes(): Promise<void> {
  routes = (await noteNativeRoutesPort.maybe()?.()) ?? [];
}

export const noteExportPort =
  createPort<
    (
      format: NoteExportFormat,
      doc: Y.Doc,
      title: string,
      names: { file(id: string): string },
    ) => Promise<void>
  >("noteExport");

export interface NoteApiContext {
  spaceId: string;
  artifact: () => Artifact;
  doc: Y.Doc;
  me: { id: string; name: string };
  editable: boolean;
}

export type NoteApiRoute = (
  url: URL,
  init: RequestInit | undefined,
  ctx: NoteApiContext,
) => Promise<Response> | null;

export const jsonResponse = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

export const errorResponse = (status: number, code: string, message: string) =>
  jsonResponse({ code, message, error: { code, message } }, status);

export async function bodyBytes(init: RequestInit | undefined): Promise<Uint8Array> {
  const body = init?.body;
  if (!body) return new Uint8Array();
  if (body instanceof Blob) return new Uint8Array(await body.arrayBuffer());
  if (body instanceof ArrayBuffer) return new Uint8Array(body);
  if (ArrayBuffer.isView(body))
    return new Uint8Array(body.buffer, body.byteOffset, body.byteLength);
  if (typeof body === "string") return new TextEncoder().encode(body);
  return new Uint8Array(await new Response(body as BodyInit).arrayBuffer());
}

export async function bodyJson<T>(init: RequestInit | undefined): Promise<T> {
  return JSON.parse(new TextDecoder().decode(await bodyBytes(init))) as T;
}

export function noteApi(ctx: NoteApiContext) {
  return (url: URL, init: RequestInit | undefined): Promise<Response> | null => {
    for (const route of routes) {
      const answered = route(url, init, ctx);
      if (answered)
        return answered.catch((cause: unknown) =>
          errorResponse(
            500,
            "LOCAL_FAILED",
            cause instanceof Error
              ? cause.message
              : typeof cause === "string"
                ? cause
                : "Something went wrong. Try again.",
          ),
        );
    }
    return null;
  };
}
