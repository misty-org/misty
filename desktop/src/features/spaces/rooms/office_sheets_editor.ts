import { jsonResult, paginate, textResult, type EditorHandler } from "@misty/runtime";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import {
  createBlankXlsxBytes,
  sheetsAction,
  sheetsClose,
  sheetsExport,
  sheetsOpen,
  sheetsRedo,
  sheetsSnapshot,
  sheetsUndo,
} from "@/features/spaces/sheets/sheets_native";
import { roomKinds } from "./room_kinds";
import { isFastForward, paceWait, useAgentPaceStore } from "./agent_pace";
import {
  broadcastLiveFrame,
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
import { bytesToBase64 } from "./office_live_room";

function parseCellAddress(address: string): { row: number; col: number } | null {
  const match = /^([A-Za-z]+)(\d+)$/.exec(address.trim());
  if (!match) return null;
  const letters = match[1].toUpperCase();
  let col = 0;
  for (let i = 0; i < letters.length; i++) col = col * 26 + (letters.charCodeAt(i) - 64);
  const row = Number(match[2]) - 1;
  return row >= 0 && col > 0 ? { row, col: col - 1 } : null;
}

function parseRange(range: string): { r1: number; c1: number; r2: number; c2: number } | null {
  const parts = range.trim().split(":");
  const start = parseCellAddress(parts[0] ?? "");
  if (!start) return null;
  const end = parts[1] ? parseCellAddress(parts[1]) : start;
  if (!end) return null;
  return {
    r1: Math.min(start.row, end.row),
    c1: Math.min(start.col, end.col),
    r2: Math.max(start.row, end.row),
    c2: Math.max(start.col, end.col),
  };
}

async function resolveSheetIndex(sessionId: string, tab: unknown): Promise<number | undefined> {
  if (typeof tab === "number" && Number.isInteger(tab)) return tab;
  if (typeof tab !== "string" || !tab.trim()) return undefined;
  const snap = await sheetsSnapshot(sessionId);
  const needle = tab.trim().toLowerCase();
  const found = snap.sheets.find(
    (s) => s.name.toLowerCase() === needle || String(s.index) === needle,
  );
  return found?.index;
}

async function applySheetOp(
  session: AgentOfficeSession,
  agentId: string,
  opName: string,
  input: Record<string, unknown>,
): Promise<OfficeToolResult | null> {
  const pace = useAgentPaceStore.getState();
  const tabRef = input.tab ?? (input.artifactId ? input.sheet : undefined);
  if (tabRef !== undefined) {
    const idx = await resolveSheetIndex(session.sessionId, tabRef);
    if (idx !== undefined) {
      await sheetsAction(session.sessionId, "setActiveSheet", { index: idx });
    }
  }
  if (opName === "set_cells") {
    if (typeof input.cells !== "object" || input.cells === null) {
      return textResult("set_cells requires a cells object mapping addresses to values.", true);
    }
    const entries = Object.entries(input.cells as Record<string, unknown>);
    const updates: Array<{ addr: string; row: number; col: number; input: string }> = [];
    for (const [addr, val] of entries) {
      const parsed = parseCellAddress(addr);
      if (parsed) {
        updates.push({
          addr: addr.toUpperCase(),
          row: parsed.row,
          col: parsed.col,
          input: String(val ?? ""),
        });
      }
    }
    updates.sort((a, b) => a.row - b.row || a.col - b.col);
    if (updates.length <= 1 || isFastForward()) {
      if (updates.length) await sheetsAction(session.sessionId, "setCells", { edits: updates });
    } else {
      const maxSteps = 32;
      const batchSize = Math.max(1, Math.ceil(updates.length / maxSteps));
      for (let i = 0; i < updates.length; i += batchSize) {
        if (isFastForward()) {
          await sheetsAction(session.sessionId, "setCells", { edits: updates.slice(i) });
          break;
        }
        const batch = updates.slice(i, i + batchSize);
        const focus = batch[batch.length - 1]!;
        await sheetsAction(session.sessionId, "setCells", { edits: batch });
        pace.updateWork(session.artifact.id, agentId, {
          detail: `Setting ${focus.addr}`,
          target: { kind: "sheets", cell: focus.addr },
        });
        session.room.setPresence({
          active: true,
          kind: "sheets",
          status: `Setting ${focus.addr}`,
          cell: focus.addr,
        });
        if (i + batchSize < updates.length) {
          const frame = await sheetsExport(session.sessionId, "xlsx");
          await broadcastLiveFrame(session, "sheets", opName, frame);
          await paceWait(55);
        }
      }
    }
    return null;
  }
  if (opName === "clear_range") {
    await sheetsAction(session.sessionId, "clearRange", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
      range: input.range,
    });
    return null;
  }
  if (opName === "copy_range") {
    const from = parseRange(String(input.from ?? ""));
    const to = parseRange(String(input.to ?? ""));
    if (!from || !to) return textResult("copy_range requires valid from and to cell ranges.", true);
    await sheetsAction(session.sessionId, "copyRange", from);
    await sheetsAction(session.sessionId, "pasteSpecial", {
      startRow: to.r1,
      startCol: to.c1,
      mode: "all",
    });
    return null;
  }
  if (opName === "replace") {
    await sheetsAction(session.sessionId, "replace", {
      query: String(input.find ?? ""),
      replacement: String(input.replace ?? ""),
    });
    return null;
  }
  if (opName === "insert_rows") {
    await sheetsAction(session.sessionId, "insertRows", {
      at: Number(input.at ?? 0),
      count: Number(input.count ?? 1),
    });
    return null;
  }
  if (opName === "delete_rows") {
    await sheetsAction(session.sessionId, "deleteRows", {
      at: Number(input.at ?? 0),
      count: Number(input.count ?? 1),
    });
    return null;
  }
  if (opName === "insert_cols") {
    await sheetsAction(session.sessionId, "insertCols", {
      at: Number(input.at ?? 0),
      count: Number(input.count ?? 1),
    });
    return null;
  }
  if (opName === "delete_cols") {
    await sheetsAction(session.sessionId, "deleteCols", {
      at: Number(input.at ?? 0),
      count: Number(input.count ?? 1),
    });
    return null;
  }
  if (opName === "sheet_add" || opName === "add_sheet") {
    await sheetsAction(session.sessionId, "addSheet", { name: String(input.title ?? "Sheet") });
    return null;
  }
  if (opName === "sheet_rename") {
    const idx = await resolveSheetIndex(session.sessionId, input.tab);
    await sheetsAction(session.sessionId, "renameSheet", {
      index: idx ?? 0,
      name: String(input.title ?? ""),
    });
    return null;
  }
  if (opName === "sheet_delete") {
    const idx = await resolveSheetIndex(session.sessionId, input.tab);
    await sheetsAction(session.sessionId, "deleteSheet", { index: idx ?? 0 });
    return null;
  }
  if (opName === "sheet_duplicate") {
    const idx = await resolveSheetIndex(session.sessionId, input.tab);
    await sheetsAction(session.sessionId, "duplicateSheet", { index: idx ?? 0 });
    return null;
  }
  if (opName === "sheet_move") {
    const idx = await resolveSheetIndex(session.sessionId, input.tab);
    await sheetsAction(session.sessionId, "moveSheet", {
      from: idx ?? 0,
      to: Number(input.toIndex ?? 0),
    });
    return null;
  }
  if (opName === "format") {
    await sheetsAction(session.sessionId, "applyStyle", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
      range: input.range,
      patch: input.style ?? {},
    });
    return null;
  }
  if (opName === "merge") {
    await sheetsAction(session.sessionId, input.unmerge === true ? "unmergeCells" : "mergeCells", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
      range: input.range,
    });
    return null;
  }
  if (opName === "freeze") {
    await sheetsAction(session.sessionId, "setFreeze", {
      rows: Number(input.rows ?? 0),
      cols: Number(input.cols ?? 0),
    });
    return null;
  }
  if (opName === "resize") {
    if (typeof input.row === "number") {
      await sheetsAction(
        session.sessionId,
        input.autoFit === true ? "autoFitRow" : "setRowHeight",
        { row: input.row, heightPx: Number(input.size ?? 24) },
      );
    }
    if (typeof input.col === "number") {
      await sheetsAction(session.sessionId, input.autoFit === true ? "autoFitCol" : "setColWidth", {
        col: input.col,
        widthPx: Number(input.size ?? 100),
      });
    }
    return null;
  }
  if (opName === "sort") {
    await sheetsAction(session.sessionId, "sortRange", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
      col: Number(input.col ?? 0),
      ascending: input.ascending !== false,
      hasHeader: input.hasHeader !== false,
    });
    return null;
  }
  if (opName === "filter") {
    await sheetsAction(
      session.sessionId,
      input.clear === true ? "clearAllFilters" : "toggleAutoFilter",
      { ...(parseRange(String(input.range ?? "")) ?? {}) },
    );
    return null;
  }
  if (opName === "remove_duplicates") {
    await sheetsAction(session.sessionId, "removeDuplicates", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
    });
    return null;
  }
  if (opName === "table_create") {
    await sheetsAction(session.sessionId, "createTable", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
      ...(typeof input.name === "string" ? { name: input.name } : {}),
    });
    return null;
  }
  if (opName === "table_delete") {
    await sheetsAction(session.sessionId, "deleteTable", { id: Number(input.tableId ?? 0) });
    return null;
  }
  if (opName === "chart_create") {
    await sheetsAction(session.sessionId, "createChart", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
      kind: String(input.kind ?? "column"),
      title: String(input.title ?? ""),
    });
    return null;
  }
  if (opName === "chart_update") {
    await sheetsAction(session.sessionId, "updateChart", {
      index: Number(input.chartId ?? 0),
      ...(typeof input.title === "string" ? { title: input.title } : {}),
      ...(typeof input.kind === "string" ? { kind: input.kind } : {}),
    });
    return null;
  }
  if (opName === "chart_delete") {
    await sheetsAction(session.sessionId, "deleteChart", { index: Number(input.chartId ?? 0) });
    return null;
  }
  if (opName === "conditional_format") {
    await sheetsAction(session.sessionId, input.clear === true ? "clearCfRules" : "addCfRule", {
      ...(parseRange(String(input.range ?? "")) ?? {}),
      ...(typeof input.rule === "object" && input.rule
        ? (input.rule as Record<string, unknown>)
        : {}),
    });
    return null;
  }
  if (opName === "data_validation") {
    await sheetsAction(
      session.sessionId,
      input.clear === true ? "clearDataValidation" : "setDataValidation",
      {
        ...(parseRange(String(input.range ?? "")) ?? {}),
        ...(typeof input.validation === "object" && input.validation
          ? (input.validation as Record<string, unknown>)
          : {}),
      },
    );
    return null;
  }
  if (opName === "named_range") {
    await sheetsAction(
      session.sessionId,
      input.remove === true ? "deleteDefinedName" : "setDefinedName",
      {
        name: String(input.name ?? ""),
        ...(typeof input.formula === "string" ? { formula: input.formula } : {}),
      },
    );
    return null;
  }
  if (opName === "comment_set") {
    const addr = parseCellAddress(String(input.cell ?? "A1")) ?? { row: 0, col: 0 };
    const op = String(input.op ?? "set");
    const cmd =
      op === "reply"
        ? "replyComment"
        : op === "resolve"
          ? "resolveComment"
          : op === "delete"
            ? "deleteComment"
            : "setComment";
    await sheetsAction(session.sessionId, cmd, {
      row: addr.row,
      col: addr.col,
      text: String(input.text ?? ""),
    });
    return null;
  }
  if (opName === "recalculate") {
    await sheetsAction(session.sessionId, "recalculate", {});
    return null;
  }
  if (opName === "undo") {
    await sheetsUndo(session.sessionId);
    return null;
  }
  if (opName === "redo") {
    await sheetsRedo(session.sessionId);
    return null;
  }
  return textResult(`Unsupported sheets operation "${opName}".`, true);
}

export function createSheetsEditorHandler(): EditorHandler {
  return async (action, input, ctx) => {
    const spaceId = resolveEditorSpaceId(input, ctx);
    if (action === "list") {
      const all = await artifactsAPI.list(spaceId);
      return jsonResult(
        paginate(
          all.filter((a) => roomKinds.sheets.opens(a.name)),
          input,
        ),
      );
    }
    if (action === "create") {
      const rawName = String(input.name ?? "Untitled.xlsx").trim();
      const name = /\.(xlsx|xlsm|ods|csv|tsv)$/i.test(rawName) ? rawName : `${rawName}.xlsx`;
      const bytes = await createBlankXlsxBytes();
      const created = await artifactsAPI.create(
        spaceId,
        name,
        new Blob([toArrayBuffer(bytes)], { type: roomKinds.sheets.mime }),
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    const query = resolveEditorArtifactQuery(input, "sheet");
    const session = await openAgentOfficeSession(
      ctx,
      "sheets",
      query,
      async (bytes, author, name) => (await sheetsOpen(bytes, name, author)).sessionId,
      sheetsClose,
      spaceId,
    );

    // When canonical `artifactId` is used, `input.sheet` names the worksheet tab.
    const tabTarget =
      input.tab !== undefined ? input.tab : input.artifactId ? input.sheet : undefined;
    if (tabTarget !== undefined) {
      const idx = await resolveSheetIndex(session.sessionId, tabTarget);
      if (idx === undefined) {
        return textResult(`Worksheet "${String(tabTarget)}" was not found.`, true);
      }
      await sheetsAction(session.sessionId, "setActiveSheet", { index: idx });
    }

    if (action === "read") {
      const snap = await sheetsSnapshot(session.sessionId);
      let rawCells = Array.isArray(snap.cells) ? snap.cells : Object.entries(snap.cells);
      if (typeof input.range === "string" && input.range.trim()) {
        const bounds = parseRange(input.range);
        if (!bounds) {
          return textResult(`Invalid cell range "${input.range}".`, true);
        }
        rawCells = rawCells.filter((entry) => {
          const cell = Array.isArray(entry) ? entry[1] : entry;
          if (!cell || typeof cell !== "object") return false;
          const r = (cell as { row?: number }).row;
          const c = (cell as { col?: number }).col;
          return (
            typeof r === "number" &&
            typeof c === "number" &&
            r >= bounds.r1 &&
            r <= bounds.r2 &&
            c >= bounds.c1 &&
            c <= bounds.c2
          );
        });
      }
      const paged = paginate(rawCells, {
        limit: input.limit,
        offset: input.offset,
        defaultLimit: 200,
        maxLimit: 500,
      });
      return jsonResult({
        artifactId: session.artifact.id,
        name: session.artifact.name,
        version: session.artifact.current_version,
        activeSheet: snap.activeSheet,
        sheets: snap.sheets,
        cells: paged,
        tables: snap.tables,
        charts: snap.charts,
        comments: snap.comments,
      });
    }
    if (action === "find") {
      const res = await sheetsAction(session.sessionId, "find", {
        query: String(input.query ?? ""),
      });
      return jsonResult(res);
    }
    if (action === "export") {
      const format = String(input.format ?? "xlsx");
      const exported = await sheetsExport(session.sessionId, format);
      if (typeof input.saveName === "string" && input.saveName.trim()) {
        const saved = await artifactsAPI.create(
          spaceId,
          input.saveName.trim(),
          new Blob([toArrayBuffer(exported)], { type: "application/octet-stream" }),
        );
        announceArtifact(saved);
        return jsonResult({ saved, format, bytes: exported.byteLength });
      }
      if (format === "csv" || format === "tsv") {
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
      detail: describeAction("sheets", action),
      target: { kind: "sheets" },
    });
    try {
      if (action === "edit") {
        const ops = Array.isArray(input.ops) ? input.ops : [];
        if (ops.length === 0) {
          return textResult("sheets.edit requires a non-empty ops array.", true);
        }
        for (const rawOp of ops) {
          if (!rawOp || typeof rawOp !== "object") {
            return textResult("Each entry in sheets.edit ops must be an object.", true);
          }
          const opRecord = rawOp as Record<string, unknown>;
          const opName = String(opRecord.op ?? opRecord.type ?? opRecord.action ?? "").trim();
          const err = await applySheetOp(session, agentId, opName, opRecord);
          if (err) return err;
        }
      } else {
        const err = await applySheetOp(session, agentId, action, input);
        if (err) return err;
      }
      const exported = await sheetsExport(session.sessionId, "xlsx");
      const saved = await persistAndBroadcast(
        session,
        "sheets",
        action,
        exported,
        roomKinds.sheets.mime,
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
