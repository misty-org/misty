import { useCallback, useEffect, useRef, useState } from "react";
import {
  jsonResult,
  openOtRoom,
  paginate,
  textResult,
  type EditorHandler,
  type MistyToolContext,
  type OtPeer,
  type OtRoomClient,
} from "@misty/sdk";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomTransport } from "@/features/spaces/apps/room_transport";
import {
  createBlankDocxBytes,
  docsAction,
  docsClose,
  docsExport,
  docsOpen,
  docsRedo,
  docsSnapshot,
  docsUndo,
} from "@/features/spaces/docs/docs_native";
import {
  createBlankPptxBytes,
  slidesAction,
  slidesClose,
  slidesExport,
  slidesOpen,
  slidesRedo,
  slidesSnapshot,
  slidesUndo,
} from "@/features/spaces/slides/slides_native";
import { roomKinds, type RoomKind } from "./room_kinds";
import { isFastForward, paceTextChunks, paceWait, useAgentPaceStore } from "./agent_pace";

export interface OfficeLiveOp {
  kind: "docs" | "sheets" | "slides";
  action: string;
  author: string;
  bytesBase64: string;
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

function base64ToBytes(encoded: string): Uint8Array {
  const binary = atob(encoded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i);
  return out;
}

export function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer;
}

export function useOfficeLiveRoom(
  spaceId: string,
  artifactId: string,
  kind: "docs" | "sheets" | "slides",
  onRemoteBytes: (bytes: Uint8Array) => void,
) {
  const [peers, setPeers] = useState<OtPeer[]>([]);
  const roomRef = useRef<OtRoomClient<OfficeLiveOp> | null>(null);
  const onRemoteRef = useRef(onRemoteBytes);
  onRemoteRef.current = onRemoteBytes;

  useEffect(() => {
    let active = true;
    let room: OtRoomClient<OfficeLiveOp> | null = null;
    void roomTransport()
      .then((transport) => {
        if (!active) return;
        room = openOtRoom<OfficeLiveOp>({
          transport,
          space: spaceId,
          fileId: artifactId,
          participant: `human:${artifactId}`,
          transform: (incoming) => incoming,
          onRemoteOp: (op) => {
            if (op.bytesBase64) onRemoteRef.current(base64ToBytes(op.bytesBase64));
          },
        });
        roomRef.current = room;
        const refreshPeers = () => {
          if (active && room) setPeers(room.peers());
        };
        room.awareness.on("change", refreshPeers);
        void room.synced.then(() => {
          if (active && room) {
            room.setPresence({ active: true, kind });
            refreshPeers();
          }
        });
      })
      .catch(() => undefined);

    return () => {
      active = false;
      room?.close();
      roomRef.current = null;
    };
  }, [spaceId, artifactId, kind]);

  const broadcastBytes = useCallback(
    async (bytes: Uint8Array, action = "edit") => {
      const room = roomRef.current;
      if (!room) return;
      try {
        await room.synced;
        await room.sendOp({ kind, action, author: "human", bytesBase64: bytesToBase64(bytes) });
      } catch {
        return;
      }
    },
    [kind],
  );

  return { peers, broadcastBytes };
}

interface AgentOfficeSession {
  key: string;
  sessionId: string;
  artifact: Artifact;
  room: OtRoomClient<OfficeLiveOp>;
  timer: number;
}

const STAY_MS = 120_000;
const officeSessions = new Map<string, AgentOfficeSession>();

async function findArtifact(spaceId: string, query: string, kind: RoomKind): Promise<Artifact> {
  const info = roomKinds[kind];
  const all = await artifactsAPI.list(spaceId);
  const needle = query.trim().toLowerCase();
  const match =
    all.find((a) => a.id === query.trim()) ??
    all.find((a) => a.name.toLowerCase() === needle) ??
    all.find((a) => a.name.toLowerCase() === `${needle}.${info.extension}`);
  if (!match || !info.opens(match.name)) {
    throw new Error(`No ${info.noun} named "${query}" was found in this Space.`);
  }
  return match;
}

function keepSession(session: AgentOfficeSession, closeEngine: (id: string) => Promise<void>) {
  window.clearTimeout(session.timer);
  session.timer = window.setTimeout(() => {
    if (officeSessions.get(session.key) === session) officeSessions.delete(session.key);
    session.room.close();
    void closeEngine(session.sessionId).catch(() => undefined);
  }, STAY_MS);
}

export async function openAgentOfficeSession(
  ctx: MistyToolContext,
  kind: "docs" | "sheets" | "slides",
  documentName: string,
  openEngine: (bytes: Uint8Array, author: string, name: string) => Promise<string>,
  closeEngine: (id: string) => Promise<void>,
): Promise<AgentOfficeSession> {
  const artifact = await findArtifact(ctx.spaceId, documentName, kind);
  const agentId = ctx.agent?.id ?? "agent";
  const agentName = ctx.agent?.name ?? "Agent";
  const key = `${kind}:${ctx.spaceId}:${artifact.id}:${agentId}`;
  const existing = officeSessions.get(key);
  if (existing) {
    keepSession(existing, closeEngine);
    return existing;
  }
  const blob = await artifactsAPI.content(ctx.spaceId, artifact.id);
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const sessionId = await openEngine(bytes, agentName, artifact.name);
  const transport = await roomTransport();
  const room = openOtRoom<OfficeLiveOp>({
    transport,
    space: ctx.spaceId,
    fileId: artifact.id,
    participant: `agent:${agentId}`,
    agent: { id: agentId, name: agentName },
    transform: (incoming) => incoming,
  });
  await room.synced.catch(() => undefined);
  room.setPresence({ active: true, kind });
  const created: AgentOfficeSession = { key, sessionId, artifact, room, timer: 0 };
  officeSessions.set(key, created);
  keepSession(created, closeEngine);
  return created;
}

export async function broadcastLiveFrame(
  session: AgentOfficeSession,
  kind: "docs" | "sheets" | "slides",
  action: string,
  bytes: Uint8Array,
) {
  await session.room
    .sendOp({ kind, action, author: session.key, bytesBase64: bytesToBase64(bytes) })
    .catch(() => undefined);
}

export async function persistAndBroadcast(
  session: AgentOfficeSession,
  kind: "docs" | "sheets" | "slides",
  action: string,
  bytes: Uint8Array,
  mime: string,
) {
  const saved = await artifactsAPI.saveVersion(
    session.artifact.space_id,
    session.artifact.id,
    new Blob([toArrayBuffer(bytes)], { type: mime }),
  );
  announceArtifact(saved);
  await broadcastLiveFrame(session, kind, action, bytes);
}

export function describeAction(kind: "docs" | "sheets" | "slides", action: string): string {
  const labels: Record<string, string> = {
    insert: "Typing in document",
    replace: "Replacing text",
    suggest: "Adding suggestion",
    format: "Formatting document",
    table_insert: "Inserting table",
    set_cells: "Filling cells",
    chart_create: "Creating chart",
    slide_add: "Adding slide",
    shape_add: "Adding shape",
    text_set: "Typing on slide",
  };
  return labels[action] ?? `Editing ${kind} (${action})`;
}

export function createDocsEditorHandler(): EditorHandler {
  return async (action, input, ctx) => {
    if (action === "list") {
      const all = await artifactsAPI.list(ctx.spaceId);
      return jsonResult(
        paginate(
          all.filter((a) => roomKinds.docs.opens(a.name)),
          input,
        ),
      );
    }
    if (action === "create") {
      const rawName = String(input.name ?? "Untitled.docx").trim();
      const name = /\.(docx|odt|rtf)$/i.test(rawName) ? rawName : `${rawName}.docx`;
      const bytes = await createBlankDocxBytes();
      const created = await artifactsAPI.create(
        ctx.spaceId,
        name,
        new Blob([toArrayBuffer(bytes)], { type: roomKinds.docs.mime }),
        typeof input.projectId === "string" ? { project_id: input.projectId } : undefined,
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    const session = await openAgentOfficeSession(
      ctx,
      "docs",
      String(input.document ?? ""),
      async (bytes, author) => (await docsOpen(bytes, author)).sessionId,
      docsClose,
    );
    if (action === "read") {
      const [snap, mdBytes] = await Promise.all([
        docsSnapshot(session.sessionId),
        docsExport(session.sessionId, "md"),
      ]);
      return jsonResult({
        name: session.artifact.name,
        stats: snap.stats,
        outline: snap.outline,
        comments: snap.comments,
        revisions: snap.revisions,
        trackChanges: snap.trackChanges,
        markdown: new TextDecoder().decode(mdBytes),
      });
    }
    if (action === "find") {
      const res = await docsAction(session.sessionId, "find", { query: String(input.query ?? "") });
      return jsonResult(res.extra ?? { matches: [] });
    }
    if (action === "export") {
      const format = String(input.format ?? "pdf");
      const exported = await docsExport(session.sessionId, format);
      if (typeof input.saveName === "string" && input.saveName.trim()) {
        const saved = await artifactsAPI.create(
          ctx.spaceId,
          input.saveName.trim(),
          new Blob([toArrayBuffer(exported)], { type: "application/octet-stream" }),
        );
        announceArtifact(saved);
        return jsonResult({ saved, format, bytes: exported.byteLength });
      }
      if (format === "md" || format === "htm") {
        return jsonResult({
          format,
          text: new TextDecoder().decode(exported),
          bytes: exported.byteLength,
        });
      }
      return jsonResult({ format, bytes: exported.byteLength, base64: bytesToBase64(exported) });
    }
    const agentId = ctx.agent?.id ?? "agent";
    const agentName = ctx.agent?.name ?? "Agent";
    const pace = useAgentPaceStore.getState();
    pace.beginWork(session.artifact.id, {
      agentId,
      name: agentName,
      detail: describeAction("docs", action),
      target: { kind: "docs" },
    });
    try {
      if (action === "insert") {
        if (typeof input.at === "string" && input.at.trim()) {
          await docsAction(session.sessionId, "jumpToNode", { node: input.at.trim() });
        }
        const fullText = String(input.text ?? "");
        const chunks = paceTextChunks(fullText);
        if (chunks.length <= 1 || isFastForward()) {
          await docsAction(session.sessionId, "insertText", { text: fullText });
        } else {
          for (let i = 0; i < chunks.length; i++) {
            if (isFastForward()) {
              const rest = chunks
                .slice(i)
                .map((c) => c.text)
                .join("");
              if (rest) await docsAction(session.sessionId, "insertText", { text: rest });
              break;
            }
            const chunk = chunks[i]!;
            const res = await docsAction(session.sessionId, "insertText", { text: chunk.text });
            const caret = res.snapshot?.caret?.rect
              ? {
                  page: res.snapshot.caret.rect.page,
                  x: res.snapshot.caret.rect.x,
                  y: res.snapshot.caret.rect.y,
                  h: res.snapshot.caret.rect.h,
                }
              : null;
            pace.updateWork(session.artifact.id, agentId, {
              detail: "Typing",
              target: { kind: "docs", caret },
            });
            session.room.setPresence({ active: true, kind: "docs", status: "Typing", caret });
            // Broadcast intermediate live frame so open Docs tabs watch words appear live
            if (i < chunks.length - 1) {
              const frame = await docsExport(session.sessionId, "docx");
              await broadcastLiveFrame(session, "docs", action, frame);
              await paceWait(chunk.pauseMs);
            }
          }
        }
      } else if (action === "replace") {
        await docsAction(session.sessionId, "replace", {
          find: String(input.find ?? ""),
          replace: String(input.replace ?? ""),
          all: input.all !== false,
        });
      } else if (action === "suggest") {
        await docsAction(session.sessionId, "setTrackChanges", { enabled: true });
        await docsAction(session.sessionId, "replace", {
          find: String(input.find ?? ""),
          replace: String(input.replace ?? ""),
          all: false,
        });
      } else if (action === "revision_decide") {
        if (typeof input.revisionId === "string" && input.revisionId.trim()) {
          await docsAction(session.sessionId, "decideRevision", {
            id: input.revisionId.trim(),
            accept: input.accept === true,
          });
        } else {
          await docsAction(session.sessionId, "decideAllRevisions", {
            accept: input.accept === true,
          });
        }
      } else if (action === "comment_add" || action === "comment") {
        await docsAction(session.sessionId, "addComment", { text: String(input.body ?? "") });
      } else if (action === "comment_resolve") {
        await docsAction(session.sessionId, "resolveComment", {
          id: String(input.commentId ?? ""),
          resolved: input.resolved !== false,
        });
      } else if (action === "comment_delete") {
        await docsAction(session.sessionId, "deleteComment", { id: String(input.commentId ?? "") });
      } else if (action === "format") {
        if (input.clear === true) await docsAction(session.sessionId, "clearFormatting", {});
        if (typeof input.style === "string")
          await docsAction(session.sessionId, "setStyle", { style: input.style });
        if (typeof input.font === "string")
          await docsAction(session.sessionId, "setFont", { font: input.font });
        if (typeof input.size === "number")
          await docsAction(session.sessionId, "setFontSize", { size: input.size });
        if (typeof input.color === "string")
          await docsAction(session.sessionId, "setTextColor", { color: input.color });
        if (typeof input.highlight === "string")
          await docsAction(session.sessionId, "setHighlight", { color: input.highlight });
        if (typeof input.bold === "boolean")
          await docsAction(session.sessionId, "toggleFormat", {
            format: "bold",
            value: input.bold,
          });
        if (typeof input.italic === "boolean")
          await docsAction(session.sessionId, "toggleFormat", {
            format: "italic",
            value: input.italic,
          });
        if (typeof input.underline === "boolean")
          await docsAction(session.sessionId, "toggleFormat", {
            format: "underline",
            value: input.underline,
          });
        if (typeof input.strike === "boolean")
          await docsAction(session.sessionId, "toggleFormat", {
            format: "strike",
            value: input.strike,
          });
        if (typeof input.alignment === "string")
          await docsAction(session.sessionId, "setAlignment", { alignment: input.alignment });
        if (typeof input.list === "string")
          await docsAction(session.sessionId, "toggleList", { kind: input.list });
        if (typeof input.lineSpacing === "number")
          await docsAction(session.sessionId, "setLineSpacing", { spacing: input.lineSpacing });
      } else if (action === "table_insert") {
        await docsAction(session.sessionId, "insertTable", {
          rows: Number(input.rows ?? 2),
          cols: Number(input.cols ?? 2),
        });
      } else if (action === "table_edit") {
        const opMap: Record<string, string> = {
          insert_row_above: "insertRowAbove",
          insert_row_below: "insertRowBelow",
          insert_col_left: "insertColLeft",
          insert_col_right: "insertColRight",
          delete_row: "deleteRow",
          delete_col: "deleteCol",
          distribute_rows: "distributeRows",
          distribute_cols: "distributeCols",
          delete_table: "deleteTable",
        };
        const cmd = opMap[String(input.op ?? "")];
        if (!cmd) return textResult(`Unsupported table_edit op: ${String(input.op ?? "")}`, true);
        await docsAction(session.sessionId, cmd, {});
      } else if (action === "insert_break") {
        await docsAction(
          session.sessionId,
          input.kind === "section" ? "insertSectionBreak" : "insertBreak",
          {},
        );
      } else if (action === "insert_hyperlink") {
        await docsAction(session.sessionId, "setHyperlink", {
          url: String(input.url ?? ""),
          text: typeof input.text === "string" ? input.text : undefined,
        });
      } else if (action === "insert_toc") {
        await docsAction(session.sessionId, "insertToc", {});
      } else if (action === "insert_note") {
        await docsAction(
          session.sessionId,
          input.kind === "endnote" ? "insertEndnote" : "insertFootnote",
          { text: String(input.text ?? "") },
        );
      } else if (action === "insert_image") {
        await docsAction(session.sessionId, "insertImage", {
          data: String(input.base64 ?? ""),
          ...(typeof input.width === "number" ? { width: input.width } : {}),
          ...(typeof input.height === "number" ? { height: input.height } : {}),
        });
      } else if (action === "insert_textbox") {
        await docsAction(session.sessionId, "insertTextBox", { text: String(input.text ?? "") });
      } else if (action === "page_setup") {
        if (typeof input.pageColor === "string")
          await docsAction(session.sessionId, "setPageColor", { color: input.pageColor });
        await docsAction(session.sessionId, "updatePageSetup", {
          ...(typeof input.orientation === "string" ? { orientation: input.orientation } : {}),
          ...(typeof input.margins === "object" && input.margins ? { margins: input.margins } : {}),
        });
      } else if (action === "set_header_footer") {
        await docsAction(session.sessionId, "editRunningContent", {
          kind: String(input.kind ?? "header"),
          text: String(input.text ?? ""),
        });
      } else if (action === "undo") {
        await docsUndo(session.sessionId);
      } else if (action === "redo") {
        await docsRedo(session.sessionId);
      }
      const exported = await docsExport(session.sessionId, "docx");
      await persistAndBroadcast(session, "docs", action, exported, roomKinds.docs.mime);
      return textResult(`Applied docs.${action} to ${session.artifact.name}.`);
    } finally {
      pace.endWork(session.artifact.id, agentId);
    }
  };
}

export function createSlidesEditorHandler(): EditorHandler {
  return async (action, input, ctx) => {
    if (action === "list") {
      const all = await artifactsAPI.list(ctx.spaceId);
      return jsonResult(
        paginate(
          all.filter((a) => roomKinds.slides.opens(a.name)),
          input,
        ),
      );
    }
    if (action === "create") {
      const rawName = String(input.name ?? "Untitled.pptx").trim();
      const name = /\.(pptx|ppsx|potx)$/i.test(rawName) ? rawName : `${rawName}.pptx`;
      const bytes = await createBlankPptxBytes();
      const created = await artifactsAPI.create(
        ctx.spaceId,
        name,
        new Blob([toArrayBuffer(bytes)], { type: roomKinds.slides.mime }),
        typeof input.projectId === "string" ? { project_id: input.projectId } : undefined,
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    const session = await openAgentOfficeSession(
      ctx,
      "slides",
      String(input.deck ?? ""),
      async (bytes, author) => (await slidesOpen(bytes, author)).sessionId,
      slidesClose,
    );
    if (action === "read") {
      const slideIdx = typeof input.slide === "number" ? input.slide : undefined;
      const snap = await slidesSnapshot(session.sessionId, slideIdx);
      return jsonResult({
        name: session.artifact.name,
        slideCount: snap.slides.length,
        slides: snap.slides,
        shapes: snap.shapes,
        comments: snap.comments,
        layouts: snap.layouts,
        themes: snap.themes,
      });
    }
    if (action === "find_text") {
      const res = await slidesAction(session.sessionId, {
        kind: "find_text",
        query: String(input.query ?? ""),
      });
      return jsonResult(res.result);
    }
    if (action === "export") {
      const rawFmt = String(input.format ?? "pdf");
      const format: "pdf" | "png" | "potx" | "pptx" | "ppsx" =
        rawFmt === "pptx" || rawFmt === "png" || rawFmt === "potx" || rawFmt === "ppsx"
          ? rawFmt
          : "pdf";
      const exported = await slidesExport(session.sessionId, format);
      if (typeof input.saveName === "string" && input.saveName.trim()) {
        const saved = await artifactsAPI.create(
          ctx.spaceId,
          input.saveName.trim(),
          new Blob([toArrayBuffer(exported)], { type: "application/octet-stream" }),
        );
        announceArtifact(saved);
        return jsonResult({ saved, format, bytes: exported.byteLength });
      }
      return jsonResult({ format, bytes: exported.byteLength, base64: bytesToBase64(exported) });
    }
    const agentId = ctx.agent?.id ?? "agent";
    const agentName = ctx.agent?.name ?? "Agent";
    const pace = useAgentPaceStore.getState();
    const slide = Number(input.slide ?? 0);
    pace.beginWork(session.artifact.id, {
      agentId,
      name: agentName,
      detail: describeAction("slides", action),
      target: { kind: "slides", slide },
    });
    try {
      if (action === "slide_add" || action === "add_slide") {
        await slidesAction(session.sessionId, {
          kind: "new_slide",
          ...(typeof input.layout === "number" ? { layout: input.layout } : {}),
        });
      } else if (action === "slide_duplicate") {
        await slidesAction(session.sessionId, { kind: "duplicate_slide", slide });
      } else if (action === "slide_move") {
        await slidesAction(session.sessionId, {
          kind: "move_slide",
          from: slide,
          to: Number(input.to ?? 0),
        });
      } else if (action === "slide_delete" || action === "delete_slide") {
        await slidesAction(session.sessionId, { kind: "delete_slide", slide });
      } else if (action === "slide_layout") {
        await slidesAction(session.sessionId, {
          kind: "change_layout",
          slide,
          layout: Number(input.layout ?? 0),
        });
      } else if (action === "slide_background") {
        await slidesAction(session.sessionId, {
          kind: "set_background",
          slide,
          fill: "solid",
          color: String(input.color ?? "#FFFFFF"),
        });
      } else if (action === "apply_theme") {
        await slidesAction(session.sessionId, {
          kind: "apply_theme",
          theme: Number(input.theme ?? 0),
        });
      } else if (action === "shape_add" || action === "add_shape") {
        await slidesAction(session.sessionId, {
          kind: "insert_shape",
          slide,
          shape: String(input.kind ?? "rectangle"),
          text: typeof input.text === "string" ? input.text : undefined,
          ...(typeof input.x === "number" ? { x: input.x } : {}),
          ...(typeof input.y === "number" ? { y: input.y } : {}),
          ...(typeof input.width === "number" ? { cx: input.width } : {}),
          ...(typeof input.height === "number" ? { cy: input.height } : {}),
        });
      } else if (action === "shape_update") {
        const node = Number(input.shapeId ?? 0);
        if (
          input.x !== undefined ||
          input.y !== undefined ||
          input.width !== undefined ||
          input.height !== undefined ||
          input.rotation !== undefined
        ) {
          await slidesAction(session.sessionId, {
            kind: "set_transform",
            slide,
            node,
            ...(typeof input.x === "number" ? { x: input.x } : {}),
            ...(typeof input.y === "number" ? { y: input.y } : {}),
            ...(typeof input.width === "number" ? { cx: input.width } : {}),
            ...(typeof input.height === "number" ? { cy: input.height } : {}),
            ...(typeof input.rotation === "number" ? { rotation: input.rotation } : {}),
          });
        }
        if (typeof input.fill === "string")
          await slidesAction(session.sessionId, {
            kind: "set_shape_fill",
            slide,
            node,
            color: input.fill,
          });
        if (typeof input.outline === "string")
          await slidesAction(session.sessionId, {
            kind: "set_shape_outline",
            slide,
            node,
            color: input.outline,
          });
        if (typeof input.link === "string")
          await slidesAction(session.sessionId, {
            kind: "set_shape_link",
            slide,
            node,
            url: input.link,
          });
        if (typeof input.altText === "string")
          await slidesAction(session.sessionId, {
            kind: "set_shape_alt_text",
            slide,
            node,
            text: input.altText,
          });
      } else if (action === "shape_delete") {
        const nodes = Array.isArray(input.shapeIds) ? input.shapeIds.map((v) => Number(v)) : [];
        await slidesAction(session.sessionId, { kind: "delete_shapes", slide, nodes });
      } else if (action === "shape_arrange") {
        const nodes = Array.isArray(input.shapeIds) ? input.shapeIds.map((v) => Number(v)) : [];
        const op = String(input.op ?? "");
        if (op === "group")
          await slidesAction(session.sessionId, { kind: "group_shapes", slide, nodes });
        else if (op === "ungroup")
          await slidesAction(session.sessionId, {
            kind: "ungroup_shape",
            slide,
            node: nodes[0] ?? 0,
          });
        else if (op === "front" || op === "back")
          await slidesAction(session.sessionId, { kind: "arrange_order", slide, nodes, order: op });
        else if (op === "flip_h" || op === "flip_v")
          await slidesAction(session.sessionId, {
            kind: "arrange_flip",
            slide,
            nodes,
            axis: op === "flip_h" ? "h" : "v",
          });
      } else if (action === "text_set" || action === "set_text") {
        await slidesAction(session.sessionId, {
          kind: "text_insert",
          slide,
          node: input.shapeId ? Number(input.shapeId) : undefined,
          text: String(input.text ?? ""),
        });
      } else if (action === "text_format") {
        await slidesAction(session.sessionId, {
          kind: "text_set_font",
          slide,
          node: Number(input.shapeId ?? 0),
          ...(typeof input.font === "string" ? { font: input.font } : {}),
          ...(typeof input.size === "number" ? { size: input.size } : {}),
          ...(typeof input.color === "string" ? { color: input.color } : {}),
          ...(typeof input.bold === "boolean" ? { bold: input.bold } : {}),
          ...(typeof input.italic === "boolean" ? { italic: input.italic } : {}),
        });
      } else if (action === "text_replace") {
        await slidesAction(session.sessionId, {
          kind: "replace_text_all",
          find: String(input.find ?? ""),
          replace: String(input.replace ?? ""),
        });
      } else if (action === "insert_picture") {
        await slidesAction(session.sessionId, {
          kind: "insert_picture",
          slide,
          data: String(input.base64 ?? ""),
          ...(typeof input.x === "number" ? { x: input.x } : {}),
          ...(typeof input.y === "number" ? { y: input.y } : {}),
          ...(typeof input.width === "number" ? { cx: input.width } : {}),
          ...(typeof input.height === "number" ? { cy: input.height } : {}),
        });
      } else if (action === "table_insert") {
        await slidesAction(session.sessionId, {
          kind: "insert_table",
          slide,
          rows: Number(input.rows ?? 2),
          cols: Number(input.cols ?? 2),
        });
      } else if (action === "table_edit") {
        await slidesAction(session.sessionId, {
          kind: "set_table_cell_text",
          slide,
          node: Number(input.shapeId ?? 0),
          row: Number(input.row ?? 0),
          col: Number(input.col ?? 0),
          text: String(input.text ?? ""),
        });
      } else if (action === "chart_insert") {
        await slidesAction(session.sessionId, {
          kind: "insert_chart",
          slide,
          chartKind: String(input.kind ?? "column"),
          title: String(input.title ?? ""),
          ...(Array.isArray(input.categories) ? { categories: input.categories } : {}),
          ...(Array.isArray(input.series) ? { series: input.series } : {}),
        });
      } else if (action === "set_notes") {
        await slidesAction(session.sessionId, {
          kind: "set_notes",
          slide,
          notes: String(input.notes ?? ""),
        });
      } else if (action === "set_transition") {
        await slidesAction(session.sessionId, {
          kind: input.allSlides === true ? "transition_to_all" : "set_transition",
          slide,
          transition: Number(input.kind ?? 2),
          durationMs: Number(input.durationMs ?? 500),
        });
      } else if (action === "comment_manage") {
        const op = String(input.op ?? "add");
        const kindMap: Record<string, string> = {
          add: "add_comment",
          reply: "reply_comment",
          resolve: "resolve_comment",
          delete: "delete_comment",
        };
        await slidesAction(session.sessionId, {
          kind: kindMap[op] ?? "add_comment",
          slide,
          ...(typeof input.text === "string" ? { text: input.text } : {}),
          ...(typeof input.commentId === "string" ? { id: input.commentId } : {}),
        });
      } else if (action === "undo") {
        await slidesUndo(session.sessionId);
      } else if (action === "redo") {
        await slidesRedo(session.sessionId);
      }
      const exported = await slidesExport(session.sessionId, "pptx");
      await persistAndBroadcast(session, "slides", action, exported, roomKinds.slides.mime);
      return textResult(`Applied slides.${action} to ${session.artifact.name}.`);
    } finally {
      pace.endWork(session.artifact.id, agentId);
    }
  };
}
