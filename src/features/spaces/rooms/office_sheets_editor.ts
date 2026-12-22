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
  toArrayBuffer,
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

export function createSheetsEditorHandler(): EditorHandler {
  return async (action, input, ctx) => {
    if (action === "list") {
      const all = await artifactsAPI.list(ctx.spaceId);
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
        ctx.spaceId,
        name,
        new Blob([toArrayBuffer(bytes)], { type: roomKinds.sheets.mime }),
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    const session = await openAgentOfficeSession(
      ctx,
      "sheets",
      String(input.sheet ?? ""),
      async (bytes, author, name) => (await sheetsOpen(bytes, name, author)).sessionId,
      sheetsClose,
    );
    if (input.tab !== undefined) {
      const idx = await resolveSheetIndex(session.sessionId, input.tab);
      if (idx !== undefined)
        await sheetsAction(session.sessionId, "setActiveSheet", { index: idx });
    }
    if (action === "read") {
      const snap = await sheetsSnapshot(session.sessionId);
      const rawCells = Array.isArray(snap.cells) ? snap.cells : Object.entries(snap.cells);
      const paged = paginate(rawCells, {
        limit: input.limit,
        offset: input.offset,
        defaultLimit: 200,
        maxLimit: 500,
      });
      return jsonResult({
        name: session.artifact.name,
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
          ctx.spaceId,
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
      if (action === "set_cells" && typeof input.cells === "object" && input.cells !== null) {
        const entries = Object.entries(input.cells as Record<string, unknown>);
        const updates: Array<{ addr: string; row: number; col: number; input: string }> = [];
        for (const [addr, val] of entries) {
          const parsed = parseCellAddress(addr);
          if (parsed)
            updates.push({
              addr: addr.toUpperCase(),
              row: parsed.row,
              col: parsed.col,
              input: String(val ?? ""),
            });
        }
        // Reading order: row-by-row, left-to-right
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
              await broadcastLiveFrame(session, "sheets", action, frame);
              await paceWait(55);
            }
          }
        }
      } else if (action === "clear_range") {
        await sheetsAction(session.sessionId, "clearRange", {
          ...(parseRange(String(input.range ?? "")) ?? {}),
          range: input.range,
        });
      } else if (action === "copy_range") {
        const from = parseRange(String(input.from ?? ""));
        const to = parseRange(String(input.to ?? ""));
        if (from && to) {
          await sheetsAction(session.sessionId, "copyRange", from);
          await sheetsAction(session.sessionId, "pasteSpecial", {
            startRow: to.r1,
            startCol: to.c1,
            mode: "all",
          });
        }
      } else if (action === "replace") {
        await sheetsAction(session.sessionId, "replace", {
          query: String(input.find ?? ""),
          replacement: String(input.replace ?? ""),
        });
      } else if (action === "insert_rows") {
        await sheetsAction(session.sessionId, "insertRows", {
          at: Number(input.at ?? 0),
          count: Number(input.count ?? 1),
        });
      } else if (action === "delete_rows") {
        await sheetsAction(session.sessionId, "deleteRows", {
          at: Number(input.at ?? 0),
          count: Number(input.count ?? 1),
        });
      } else if (action === "insert_cols") {
        await sheetsAction(session.sessionId, "insertCols", {
          at: Number(input.at ?? 0),
          count: Number(input.count ?? 1),
        });
      } else if (action === "delete_cols") {
        await sheetsAction(session.sessionId, "deleteCols", {
          at: Number(input.at ?? 0),
          count: Number(input.count ?? 1),
        });
      } else if (action === "sheet_add" || action === "add_sheet") {
        await sheetsAction(session.sessionId, "addSheet", { name: String(input.title ?? "Sheet") });
      } else if (action === "sheet_rename") {
        const idx = await resolveSheetIndex(session.sessionId, input.tab);
        await sheetsAction(session.sessionId, "renameSheet", {
          index: idx ?? 0,
          name: String(input.title ?? ""),
        });
      } else if (action === "sheet_delete") {
        const idx = await resolveSheetIndex(session.sessionId, input.tab);
        await sheetsAction(session.sessionId, "deleteSheet", { index: idx ?? 0 });
      } else if (action === "sheet_duplicate") {
        const idx = await resolveSheetIndex(session.sessionId, input.tab);
        await sheetsAction(session.sessionId, "duplicateSheet", {
          index: idx ?? 0,
        });
      } else if (action === "sheet_move") {
        const idx = await resolveSheetIndex(session.sessionId, input.tab);
        await sheetsAction(session.sessionId, "moveSheet", {
          from: idx ?? 0,
          to: Number(input.toIndex ?? 0),
        });
      } else if (action === "format") {
        await sheetsAction(session.sessionId, "applyStyle", {
          ...(parseRange(String(input.range ?? "")) ?? {}),
          range: input.range,
          patch: input.style ?? {},
        });
      } else if (action === "merge") {
        await sheetsAction(
          session.sessionId,
          input.unmerge === true ? "unmergeCells" : "mergeCells",
          { ...(parseRange(String(input.range ?? "")) ?? {}), range: input.range },
        );
      } else if (action === "freeze") {
        await sheetsAction(session.sessionId, "setFreeze", {
          rows: Number(input.rows ?? 0),
          cols: Number(input.cols ?? 0),
        });
      } else if (action === "resize") {
        if (typeof input.row === "number") {
          await sheetsAction(
            session.sessionId,
            input.autoFit === true ? "autoFitRow" : "setRowHeight",
            { row: input.row, heightPx: Number(input.size ?? 24) },
          );
        }
        if (typeof input.col === "number") {
          await sheetsAction(
            session.sessionId,
            input.autoFit === true ? "autoFitCol" : "setColWidth",
            { col: input.col, widthPx: Number(input.size ?? 100) },
          );
        }
      } else if (action === "sort") {
        await sheetsAction(session.sessionId, "sortRange", {
          ...(parseRange(String(input.range ?? "")) ?? {}),
          col: Number(input.col ?? 0),
          ascending: input.ascending !== false,
          hasHeader: input.hasHeader !== false,
        });
      } else if (action === "filter") {
        await sheetsAction(
          session.sessionId,
          input.clear === true ? "clearAllFilters" : "toggleAutoFilter",
          { ...(parseRange(String(input.range ?? "")) ?? {}) },
        );
      } else if (action === "remove_duplicates") {
        await sheetsAction(session.sessionId, "removeDuplicates", {
          ...(parseRange(String(input.range ?? "")) ?? {}),
        });
      } else if (action === "table_create") {
        await sheetsAction(session.sessionId, "createTable", {
          ...(parseRange(String(input.range ?? "")) ?? {}),
          ...(typeof input.name === "string" ? { name: input.name } : {}),
        });
      } else if (action === "table_delete") {
        await sheetsAction(session.sessionId, "deleteTable", { id: Number(input.tableId ?? 0) });
      } else if (action === "chart_create") {
        await sheetsAction(session.sessionId, "createChart", {
          ...(parseRange(String(input.range ?? "")) ?? {}),
          kind: String(input.kind ?? "column"),
          title: String(input.title ?? ""),
        });
      } else if (action === "chart_update") {
        await sheetsAction(session.sessionId, "updateChart", {
          index: Number(input.chartId ?? 0),
          ...(typeof input.title === "string" ? { title: input.title } : {}),
          ...(typeof input.kind === "string" ? { kind: input.kind } : {}),
        });
      } else if (action === "chart_delete") {
        await sheetsAction(session.sessionId, "deleteChart", { index: Number(input.chartId ?? 0) });
      } else if (action === "conditional_format") {
        await sheetsAction(session.sessionId, input.clear === true ? "clearCfRules" : "addCfRule", {
          ...(parseRange(String(input.range ?? "")) ?? {}),
          ...(typeof input.rule === "object" && input.rule
            ? (input.rule as Record<string, unknown>)
            : {}),
        });
      } else if (action === "data_validation") {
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
      } else if (action === "named_range") {
        await sheetsAction(
          session.sessionId,
          input.remove === true ? "deleteDefinedName" : "setDefinedName",
          {
            name: String(input.name ?? ""),
            ...(typeof input.formula === "string" ? { formula: input.formula } : {}),
          },
        );
      } else if (action === "comment_set") {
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
      } else if (action === "recalculate") {
        await sheetsAction(session.sessionId, "recalculate", {});
      } else if (action === "undo") {
        await sheetsUndo(session.sessionId);
      } else if (action === "redo") {
        await sheetsRedo(session.sessionId);
      }
      const exported = await sheetsExport(session.sessionId, "xlsx");
      await persistAndBroadcast(session, "sheets", action, exported, roomKinds.sheets.mime);
      return textResult(`Applied sheets.${action} to ${session.artifact.name}.`);
    } finally {
      pace.endWork(session.artifact.id, agentId);
    }
  };
}
