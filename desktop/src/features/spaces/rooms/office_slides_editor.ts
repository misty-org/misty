import { jsonResult, paginate, textResult, type EditorHandler } from "@misty/runtime";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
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
import { roomKinds } from "./room_kinds";
import { bytesToBase64 } from "./office_live_room";
import { useAgentPaceStore } from "./agent_pace";
import {
  describeAction,
  openAgentOfficeSession,
  persistAndBroadcast,
  resolveEditorArtifactQuery,
  resolveEditorSpaceId,
  toArrayBuffer,
  verifyBaseVersion,
  type AgentOfficeSession,
  type OfficeToolResult,
} from "./office_collab";

async function applySlideOp(
  session: AgentOfficeSession,
  opName: string,
  input: Record<string, unknown>,
): Promise<OfficeToolResult | null> {
  const slide = Number(input.slide ?? input.slideIndex ?? 0);
  if (opName === "slide_add" || opName === "add_slide") {
    await slidesAction(session.sessionId, {
      type: "new_slide",
      ...(typeof input.layout === "number" ? { layout: input.layout } : {}),
    });
    return null;
  }
  if (opName === "slide_duplicate") {
    await slidesAction(session.sessionId, { type: "duplicate_slide", slide });
    return null;
  }
  if (opName === "slide_move") {
    await slidesAction(session.sessionId, {
      type: "move_slide",
      from: slide,
      to: Number(input.to ?? 0),
    });
    return null;
  }
  if (opName === "slide_delete" || opName === "delete_slide") {
    await slidesAction(session.sessionId, { type: "delete_slide", slide });
    return null;
  }
  if (opName === "slide_layout") {
    await slidesAction(session.sessionId, {
      type: "change_layout",
      slide,
      layout: Number(input.layout ?? 0),
    });
    return null;
  }
  if (opName === "slide_background") {
    await slidesAction(session.sessionId, {
      type: "set_background",
      slide,
      fill: "solid",
      color: String(input.color ?? ""),
    });
    return null;
  }
  if (opName === "apply_theme") {
    await slidesAction(session.sessionId, { type: "apply_theme", theme: Number(input.theme ?? 0) });
    return null;
  }
  if (opName === "shape_add" || opName === "add_shape") {
    await slidesAction(session.sessionId, {
      type: "insert_shape",
      slide,
      kind: String(input.kind ?? "rectangle"),
      text: typeof input.text === "string" ? input.text : undefined,
      ...(typeof input.x === "number" ? { x: input.x } : {}),
      ...(typeof input.y === "number" ? { y: input.y } : {}),
      ...(typeof input.width === "number" ? { cx: input.width } : {}),
      ...(typeof input.height === "number" ? { cy: input.height } : {}),
    });
    return null;
  }
  if (opName === "shape_update") {
    const node = Number(input.shapeId ?? 0);
    if (
      input.x !== undefined ||
      input.y !== undefined ||
      input.width !== undefined ||
      input.height !== undefined ||
      input.rotation !== undefined
    ) {
      await slidesAction(session.sessionId, {
        type: "set_transform",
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
        type: "set_shape_fill",
        slide,
        node,
        color: input.fill,
      });
    if (typeof input.outline === "string")
      await slidesAction(session.sessionId, {
        type: "set_shape_outline",
        slide,
        node,
        color: input.outline,
      });
    if (typeof input.link === "string")
      await slidesAction(session.sessionId, {
        type: "set_shape_link",
        slide,
        node,
        url: input.link,
      });
    if (typeof input.altText === "string")
      await slidesAction(session.sessionId, {
        type: "set_shape_alt_text",
        slide,
        node,
        text: input.altText,
      });
    return null;
  }
  if (opName === "shape_delete") {
    const nodes = Array.isArray(input.shapeIds) ? input.shapeIds.map((v) => Number(v)) : [];
    await slidesAction(session.sessionId, { type: "delete_shapes", slide, nodes });
    return null;
  }
  if (opName === "shape_arrange") {
    const nodes = Array.isArray(input.shapeIds) ? input.shapeIds.map((v) => Number(v)) : [];
    const op = String(input.op ?? "");
    if (op === "group")
      await slidesAction(session.sessionId, { type: "group_shapes", slide, nodes });
    else if (op === "ungroup")
      await slidesAction(session.sessionId, { type: "ungroup_shape", slide, node: nodes[0] ?? 0 });
    else if (op === "front" || op === "back")
      await slidesAction(session.sessionId, { type: "arrange_order", slide, nodes, order: op });
    else if (op === "flip_h" || op === "flip_v")
      await slidesAction(session.sessionId, {
        type: "arrange_flip",
        slide,
        nodes,
        axis: op === "flip_h" ? "h" : "v",
      });
    else return textResult(`Unsupported shape_arrange op "${op}".`, true);
    return null;
  }
  if (opName === "text_set" || opName === "set_text") {
    await slidesAction(session.sessionId, {
      type: "text_insert",
      slide,
      node: input.shapeId ? Number(input.shapeId) : undefined,
      text: String(input.text ?? ""),
    });
    return null;
  }
  if (opName === "text_format") {
    await slidesAction(session.sessionId, {
      type: "text_set_font",
      slide,
      node: Number(input.shapeId ?? 0),
      ...(typeof input.font === "string" ? { font: input.font } : {}),
      ...(typeof input.size === "number" ? { size: input.size } : {}),
      ...(typeof input.color === "string" ? { color: input.color } : {}),
      ...(typeof input.bold === "boolean" ? { bold: input.bold } : {}),
      ...(typeof input.italic === "boolean" ? { italic: input.italic } : {}),
    });
    return null;
  }
  if (opName === "text_replace") {
    await slidesAction(session.sessionId, {
      type: "replace_text_all",
      find: String(input.find ?? ""),
      replace: String(input.replace ?? ""),
    });
    return null;
  }
  if (opName === "insert_picture") {
    await slidesAction(session.sessionId, {
      type: "insert_picture",
      slide,
      data: String(input.base64 ?? ""),
      ...(typeof input.x === "number" ? { x: input.x } : {}),
      ...(typeof input.y === "number" ? { y: input.y } : {}),
      ...(typeof input.width === "number" ? { cx: input.width } : {}),
      ...(typeof input.height === "number" ? { cy: input.height } : {}),
    });
    return null;
  }
  if (opName === "table_insert") {
    await slidesAction(session.sessionId, {
      type: "insert_table",
      slide,
      rows: Number(input.rows ?? 2),
      cols: Number(input.cols ?? 2),
    });
    return null;
  }
  if (opName === "table_edit") {
    await slidesAction(session.sessionId, {
      type: "set_table_cell_text",
      slide,
      node: Number(input.shapeId ?? 0),
      row: Number(input.row ?? 0),
      col: Number(input.col ?? 0),
      text: String(input.text ?? ""),
    });
    return null;
  }
  if (opName === "chart_insert") {
    await slidesAction(session.sessionId, {
      type: "insert_chart",
      slide,
      chartKind: String(input.kind ?? "column"),
      title: String(input.title ?? ""),
      ...(Array.isArray(input.categories) ? { categories: input.categories } : {}),
      ...(Array.isArray(input.series) ? { series: input.series } : {}),
    });
    return null;
  }
  if (opName === "set_notes") {
    await slidesAction(session.sessionId, {
      type: "set_notes",
      slide,
      notes: String(input.notes ?? ""),
    });
    return null;
  }
  if (opName === "set_transition") {
    await slidesAction(session.sessionId, {
      type: input.allSlides === true ? "transition_to_all" : "set_transition",
      slide,
      transition: Number(input.kind ?? 2),
      durationMs: Number(input.durationMs ?? 500),
    });
    return null;
  }
  if (opName === "comment_manage") {
    const op = String(input.op ?? "add");
    const kindMap: Record<string, string> = {
      add: "add_comment",
      reply: "reply_comment",
      resolve: "resolve_comment",
      delete: "delete_comment",
    };
    const mapped = kindMap[op];
    if (!mapped) return textResult(`Unsupported comment_manage op "${op}".`, true);
    await slidesAction(session.sessionId, {
      type: mapped,
      slide,
      ...(typeof input.text === "string" ? { text: input.text } : {}),
      ...(typeof input.commentId === "string" ? { id: input.commentId } : {}),
    });
    return null;
  }
  if (opName === "undo") {
    await slidesUndo(session.sessionId);
    return null;
  }
  if (opName === "redo") {
    await slidesRedo(session.sessionId);
    return null;
  }
  return textResult(`Unsupported slides operation "${opName}".`, true);
}

export function createSlidesEditorHandler(): EditorHandler {
  return async (action, input, ctx) => {
    const spaceId = resolveEditorSpaceId(input, ctx);
    if (action === "list") {
      const all = await artifactsAPI.list(spaceId);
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
        spaceId,
        name,
        new Blob([toArrayBuffer(bytes)], { type: roomKinds.slides.mime }),
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    const query = resolveEditorArtifactQuery(input, "deck");
    const session = await openAgentOfficeSession(
      ctx,
      "slides",
      query,
      async (bytes, author) => (await slidesOpen(bytes, author)).sessionId,
      slidesClose,
      spaceId,
    );
    if (action === "read") {
      const slideIdx =
        typeof input.slideIndex === "number"
          ? input.slideIndex
          : typeof input.slide === "number"
            ? input.slide
            : undefined;
      const snap = await slidesSnapshot(session.sessionId, slideIdx);
      return jsonResult({
        artifactId: session.artifact.id,
        name: session.artifact.name,
        version: session.artifact.current_version,
        slideCount: snap.slides.length,
        slides: snap.slides,
        shapes: snap.shapes,
        comments: snap.comments,
        layouts: snap.layouts,
        themes: snap.themes,
      });
    }
    if (action === "render") {
      const slideIndex =
        typeof input.slideIndex === "number" && Number.isInteger(input.slideIndex)
          ? input.slideIndex
          : 0;
      const snap = await slidesSnapshot(session.sessionId);
      if (slideIndex < 0 || (snap.slides.length > 0 && slideIndex >= snap.slides.length)) {
        return textResult(
          `Slide index ${slideIndex} is out of range (deck has ${snap.slides.length} slides).`,
          true,
        );
      }
      const png = await slidesExport(session.sessionId, "png", slideIndex);
      return jsonResult({
        artifactId: session.artifact.id,
        name: session.artifact.name,
        slideIndex,
        format: "png",
        bytes: png.byteLength,
        base64: bytesToBase64(png),
      });
    }
    if (action === "find_text") {
      const res = await slidesAction(session.sessionId, {
        type: "find_text",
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
          spaceId,
          input.saveName.trim(),
          new Blob([toArrayBuffer(exported)], { type: "application/octet-stream" }),
        );
        announceArtifact(saved);
        return jsonResult({ saved, format, bytes: exported.byteLength });
      }
      return jsonResult({ format, bytes: exported.byteLength, base64: bytesToBase64(exported) });
    }

    const versionConflict = await verifyBaseVersion(session, input);
    if (versionConflict) return versionConflict;

    const agentId = ctx.agent?.id ?? "agent";
    const agentName = ctx.agent?.name ?? "Agent";
    const pace = useAgentPaceStore.getState();
    const slide = Number(input.slide ?? input.slideIndex ?? 0);
    pace.beginWork(session.artifact.id, {
      agentId,
      name: agentName,
      detail: describeAction("slides", action),
      target: { kind: "slides", slide },
    });
    try {
      if (action === "edit") {
        const ops = Array.isArray(input.ops) ? input.ops : [];
        if (ops.length === 0) {
          return textResult("slides.edit requires a non-empty ops array.", true);
        }
        for (const rawOp of ops) {
          if (!rawOp || typeof rawOp !== "object") {
            return textResult("Each entry in slides.edit ops must be an object.", true);
          }
          const opRecord = rawOp as Record<string, unknown>;
          const opName = String(opRecord.op ?? opRecord.type ?? opRecord.action ?? "").trim();
          const err = await applySlideOp(session, opName, opRecord);
          if (err) return err;
        }
      } else {
        const err = await applySlideOp(session, action, input);
        if (err) return err;
      }
      const exported = await slidesExport(session.sessionId, "pptx");
      const saved = await persistAndBroadcast(
        session,
        "slides",
        action,
        exported,
        roomKinds.slides.mime,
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
