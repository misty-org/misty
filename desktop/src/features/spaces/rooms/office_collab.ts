import {
  jsonResult,
  openOtRoom,
  paginate,
  textResult,
  type EditorHandler,
  type MistyToolContext,
  type OtRoomClient,
} from "@misty/runtime";

export type OfficeToolResult = ReturnType<typeof textResult>;
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomTransport } from "@/features/spaces/rooms/room_transport";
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
import { roomKinds, type RoomKind } from "./room_kinds";
import { bytesToBase64, type OfficeLiveOp } from "./office_live_room";
import { isFastForward, paceTextChunks, paceWait, useAgentPaceStore } from "./agent_pace";

export function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer;
}

export interface AgentOfficeSession {
  key: string;
  sessionId: string;
  artifact: Artifact;
  room: OtRoomClient<OfficeLiveOp>;
  timer: number;
}

const STAY_MS = 120_000;
const officeSessions = new Map<string, AgentOfficeSession>();

export function resolveEditorSpaceId(
  input: Record<string, unknown>,
  ctx: MistyToolContext,
): string {
  return typeof input.spaceId === "string" && input.spaceId.trim()
    ? input.spaceId.trim()
    : ctx.spaceId;
}

export function resolveEditorArtifactQuery(
  input: Record<string, unknown>,
  legacyKey: "document" | "sheet" | "deck",
): string {
  if (typeof input.artifactId === "string" && input.artifactId.trim()) {
    return input.artifactId.trim();
  }
  const legacy = input[legacyKey];
  return typeof legacy === "string" ? legacy.trim() : "";
}

export async function verifyBaseVersion(
  session: AgentOfficeSession,
  input: Record<string, unknown>,
): Promise<OfficeToolResult | null> {
  const raw =
    typeof input.baseVersion === "number"
      ? input.baseVersion
      : typeof input.base_version === "number"
        ? input.base_version
        : undefined;
  if (raw === undefined) return null;
  if (!Number.isFinite(raw) || !Number.isInteger(raw) || raw < 0) {
    return textResult(
      `Invalid baseVersion "${String(raw)}": expected a non-negative integer.`,
      true,
    );
  }
  const latest = await artifactsAPI
    .get(session.artifact.space_id, session.artifact.id)
    .catch(() => session.artifact);
  session.artifact = latest;
  if (latest.current_version !== raw) {
    return textResult(
      `Version conflict on "${latest.name}": expected version ${raw}, but current version is ${latest.current_version}. Read the latest document before editing.`,
      true,
    );
  }
  return null;
}

async function findArtifact(spaceId: string, query: string, kind: RoomKind): Promise<Artifact> {
  const info = roomKinds[kind];
  const needle = query.trim().toLowerCase();
  if (!needle) {
    throw new Error(`Missing artifactId for ${info.noun}.`);
  }
  const all = await artifactsAPI.list(spaceId);
  const match =
    all.find((a) => a.id === query.trim()) ??
    all.find((a) => a.name.toLowerCase() === needle) ??
    all.find((a) => a.name.toLowerCase() === `${needle}.${info.extension}`);
  if (!match || !info.opens(match.name)) {
    throw new Error(`No ${info.noun} matching "${query}" was found in this Space.`);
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
  artifactQuery: string,
  openEngine: (bytes: Uint8Array, author: string, name: string) => Promise<string>,
  closeEngine: (id: string) => Promise<void>,
  spaceIdOverride?: string,
): Promise<AgentOfficeSession> {
  const spaceId = spaceIdOverride || ctx.spaceId;
  const artifact = await findArtifact(spaceId, artifactQuery, kind);
  const agentId = ctx.agent?.id ?? "agent";
  const agentName = ctx.agent?.name ?? "Agent";
  const key = `${kind}:${spaceId}:${artifact.id}:${agentId}`;
  const existing = officeSessions.get(key);
  if (existing && existing.artifact.current_version === artifact.current_version) {
    existing.artifact = artifact;
    keepSession(existing, closeEngine);
    return existing;
  }
  if (existing) {
    officeSessions.delete(key);
    existing.room.close();
    void closeEngine(existing.sessionId).catch(() => undefined);
  }
  const blob = await artifactsAPI.content(spaceId, artifact.id);
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const sessionId = await openEngine(bytes, agentName, artifact.name);
  const transport = await roomTransport();
  const room = openOtRoom<OfficeLiveOp>({
    transport,
    space: spaceId,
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
): Promise<Artifact> {
  const saved = await artifactsAPI.saveVersion(
    session.artifact.space_id,
    session.artifact.id,
    new Blob([toArrayBuffer(bytes)], { type: mime }),
  );
  session.artifact = saved;
  announceArtifact(saved);
  await broadcastLiveFrame(session, kind, action, bytes);
  return saved;
}

export function describeAction(kind: "docs" | "sheets" | "slides", action: string): string {
  const labels: Record<string, string> = {
    edit: `Editing ${kind}`,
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

async function applyDocOp(
  session: AgentOfficeSession,
  agentId: string,
  opName: string,
  input: Record<string, unknown>,
): Promise<OfficeToolResult | null> {
  const pace = useAgentPaceStore.getState();
  if (opName === "insert") {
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
        if (i < chunks.length - 1) {
          const frame = await docsExport(session.sessionId, "docx");
          await broadcastLiveFrame(session, "docs", opName, frame);
          await paceWait(chunk.pauseMs);
        }
      }
    }
    return null;
  }
  if (opName === "replace") {
    await docsAction(session.sessionId, "replace", {
      find: String(input.find ?? ""),
      replace: String(input.replace ?? ""),
      all: input.all !== false,
    });
    return null;
  }
  if (opName === "suggest") {
    await docsAction(session.sessionId, "setTrackChanges", { enabled: true });
    await docsAction(session.sessionId, "replace", {
      find: String(input.find ?? ""),
      replace: String(input.replace ?? ""),
      all: false,
    });
    return null;
  }
  if (opName === "revision_decide") {
    if (typeof input.revisionId === "string" && input.revisionId.trim()) {
      await docsAction(session.sessionId, "decideRevision", {
        id: input.revisionId.trim(),
        accept: input.accept === true,
      });
    } else {
      await docsAction(session.sessionId, "decideAllRevisions", { accept: input.accept === true });
    }
    return null;
  }
  if (opName === "comment_add" || opName === "comment") {
    await docsAction(session.sessionId, "addComment", {
      text: String(input.body ?? input.text ?? ""),
    });
    return null;
  }
  if (opName === "comment_resolve") {
    await docsAction(session.sessionId, "resolveComment", {
      id: String(input.commentId ?? ""),
      resolved: input.resolved !== false,
    });
    return null;
  }
  if (opName === "comment_delete") {
    await docsAction(session.sessionId, "deleteComment", { id: String(input.commentId ?? "") });
    return null;
  }
  if (opName === "format") {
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
    for (const fmt of ["bold", "italic", "underline", "strike"] as const) {
      if (typeof input[fmt] === "boolean")
        await docsAction(session.sessionId, "toggleFormat", { format: fmt, value: input[fmt] });
    }
    if (typeof input.alignment === "string")
      await docsAction(session.sessionId, "setAlignment", { alignment: input.alignment });
    if (typeof input.list === "string")
      await docsAction(session.sessionId, "toggleList", { kind: input.list });
    if (typeof input.lineSpacing === "number")
      await docsAction(session.sessionId, "setLineSpacing", { spacing: input.lineSpacing });
    return null;
  }
  if (opName === "table_insert") {
    await docsAction(session.sessionId, "insertTable", {
      rows: Number(input.rows ?? 2),
      cols: Number(input.cols ?? 2),
    });
    return null;
  }
  if (opName === "table_edit") {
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
    return null;
  }
  if (opName === "insert_break") {
    await docsAction(
      session.sessionId,
      input.kind === "section" ? "insertSectionBreak" : "insertBreak",
      {},
    );
    return null;
  }
  if (opName === "insert_hyperlink") {
    await docsAction(session.sessionId, "setHyperlink", {
      url: String(input.url ?? ""),
      text: typeof input.text === "string" ? input.text : undefined,
    });
    return null;
  }
  if (opName === "insert_toc") {
    await docsAction(session.sessionId, "insertToc", {});
    return null;
  }
  if (opName === "insert_note") {
    await docsAction(
      session.sessionId,
      input.kind === "endnote" ? "insertEndnote" : "insertFootnote",
      { text: String(input.text ?? "") },
    );
    return null;
  }
  if (opName === "insert_image") {
    await docsAction(session.sessionId, "insertImage", {
      data: String(input.base64 ?? ""),
      ...(typeof input.width === "number" ? { width: input.width } : {}),
      ...(typeof input.height === "number" ? { height: input.height } : {}),
    });
    return null;
  }
  if (opName === "insert_textbox") {
    await docsAction(session.sessionId, "insertTextBox", { text: String(input.text ?? "") });
    return null;
  }
  if (opName === "page_setup") {
    if (typeof input.pageColor === "string")
      await docsAction(session.sessionId, "setPageColor", { color: input.pageColor });
    await docsAction(session.sessionId, "updatePageSetup", {
      ...(typeof input.orientation === "string" ? { orientation: input.orientation } : {}),
      ...(typeof input.margins === "object" && input.margins ? { margins: input.margins } : {}),
    });
    return null;
  }
  if (opName === "set_header_footer") {
    await docsAction(session.sessionId, "editRunningContent", {
      kind: String(input.kind ?? "header"),
      text: String(input.text ?? ""),
    });
    return null;
  }
  if (opName === "undo") {
    await docsUndo(session.sessionId);
    return null;
  }
  if (opName === "redo") {
    await docsRedo(session.sessionId);
    return null;
  }
  return textResult(`Unsupported docs operation "${opName}".`, true);
}

export function createDocsEditorHandler(): EditorHandler {
  return async (action, input, ctx) => {
    const spaceId = resolveEditorSpaceId(input, ctx);
    if (action === "list") {
      const all = await artifactsAPI.list(spaceId);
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
        spaceId,
        name,
        new Blob([toArrayBuffer(bytes)], { type: roomKinds.docs.mime }),
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    const query = resolveEditorArtifactQuery(input, "document");
    const session = await openAgentOfficeSession(
      ctx,
      "docs",
      query,
      async (bytes, author) => (await docsOpen(bytes, author)).sessionId,
      docsClose,
      spaceId,
    );
    if (action === "read") {
      const [snap, mdBytes] = await Promise.all([
        docsSnapshot(session.sessionId),
        docsExport(session.sessionId, "md"),
      ]);
      return jsonResult({
        artifactId: session.artifact.id,
        name: session.artifact.name,
        version: session.artifact.current_version,
        stats: snap.stats,
        outline: snap.outline,
        comments: snap.comments,
        revisions: snap.revisions,
        trackChanges: snap.trackChanges,
        markdown: new TextDecoder().decode(mdBytes),
      });
    }
    if (action === "find") {
      const res = await docsAction(session.sessionId, "find", {
        query: String(input.query ?? ""),
        matchCase: input.matchCase === true,
      });
      return jsonResult(res.extra ?? { matches: [] });
    }
    if (action === "render") {
      const [snap, pdfBytes] = await Promise.all([
        docsSnapshot(session.sessionId),
        docsExport(session.sessionId, "pdf"),
      ]);
      const requestedPage =
        typeof input.page === "number" && Number.isInteger(input.page) && input.page >= 1
          ? input.page
          : 1;
      if (snap.pageCount > 0 && requestedPage > snap.pageCount) {
        return textResult(
          `Page ${requestedPage} is out of range (document has ${snap.pageCount} pages).`,
          true,
        );
      }
      return jsonResult({
        artifactId: session.artifact.id,
        name: session.artifact.name,
        page: requestedPage,
        pageCount: snap.pageCount,
        format: "pdf",
        bytes: pdfBytes.byteLength,
        base64: bytesToBase64(pdfBytes),
      });
    }
    if (action === "export") {
      const format = String(input.format ?? "pdf");
      const exported = await docsExport(session.sessionId, format);
      if (typeof input.saveName === "string" && input.saveName.trim()) {
        const saved = await artifactsAPI.create(
          spaceId,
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

    const versionConflict = await verifyBaseVersion(session, input);
    if (versionConflict) return versionConflict;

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
      if (action === "edit") {
        const ops = Array.isArray(input.ops) ? input.ops : [];
        if (ops.length === 0) {
          return textResult("docs.edit requires a non-empty ops array.", true);
        }
        for (const rawOp of ops) {
          if (!rawOp || typeof rawOp !== "object") {
            return textResult("Each entry in docs.edit ops must be an object.", true);
          }
          const opRecord = rawOp as Record<string, unknown>;
          const opName = String(opRecord.op ?? opRecord.type ?? opRecord.action ?? "").trim();
          const err = await applyDocOp(session, agentId, opName, opRecord);
          if (err) return err;
        }
      } else {
        const err = await applyDocOp(session, agentId, action, input);
        if (err) return err;
      }
      const exported = await docsExport(session.sessionId, "docx");
      const saved = await persistAndBroadcast(
        session,
        "docs",
        action,
        exported,
        roomKinds.docs.mime,
      );
      return jsonResult({
        artifactId: saved.id,
        name: saved.name,
        version: saved.current_version,
        action,
      });
    } finally {
      pace.endWork(session.artifact.id, agentId);
    }
  };
}

export { createSlidesEditorHandler } from "./office_slides_editor";
