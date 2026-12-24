import { create } from "zustand";
import {
  detectLspLanguage,
  uriToRelativePath,
  type LspLanguage,
  type LspServerStatus,
} from "./editor_lsp_types";

export type EditorDiagnosticSeverity = "error" | "warning" | "info";

/** One problem in the code, as an error list shows it. */
export interface EditorDiagnosticItem {
  id: string;
  path: string;
  line: number;
  column: number;
  severity: EditorDiagnosticSeverity;
  message: string;
  source?: string;
  code?: string;
}

interface RawLspDiagnostic {
  range?: {
    start?: { line?: number; character?: number };
  };
  severity?: number;
  message?: string;
  source?: string;
  code?: string | number;
}

const SEVERITY_ORDER: Record<EditorDiagnosticSeverity, number> = {
  error: 0,
  warning: 1,
  info: 2,
};

function mapSeverity(code?: number): EditorDiagnosticSeverity {
  if (code === 1) return "error";
  if (code === 2) return "warning";
  return "info";
}

interface DiagnosticsStoreState {
  /** targetKey -> (fileUri -> diagnostics[]) */
  byTarget: ReadonlyMap<string, ReadonlyMap<string, readonly EditorDiagnosticItem[]>>;
  /** `${targetKey}::${language}` -> latest LspServerStatus */
  statuses: ReadonlyMap<string, LspServerStatus>;
}

export const useEditorDiagnosticsStore = create<DiagnosticsStoreState>(() => ({
  byTarget: new Map(),
  statuses: new Map(),
}));

export function lspStatusKey(targetKey: string, language: LspLanguage): string {
  return `${targetKey}::${language}`;
}

export function setLspServerStatus(targetKey: string, status: LspServerStatus): void {
  const key = lspStatusKey(targetKey, status.language);
  useEditorDiagnosticsStore.setState((state) => {
    const statuses = new Map(state.statuses);
    statuses.set(key, status);
    return { statuses };
  });
}

export function publishLspDiagnostics(
  targetKey: string,
  root: string,
  uri: string,
  rawList: readonly RawLspDiagnostic[],
): void {
  // Problems in a library's own files aren't the project's, and can't be opened here.
  const relative = uriToRelativePath(root, uri);
  if (!relative) return;
  const items: EditorDiagnosticItem[] = rawList
    .filter((item) => typeof item.message === "string" && item.message.trim().length > 0)
    .map((item, idx) => {
      const line = Math.max(1, (item.range?.start?.line ?? 0) + 1);
      const column = Math.max(1, (item.range?.start?.character ?? 0) + 1);
      return {
        id: `${uri}:${line}:${column}:${idx}`,
        path: relative,
        line,
        column,
        severity: mapSeverity(item.severity),
        message: item.message!.trim(),
        source: typeof item.source === "string" ? item.source : undefined,
        code: item.code !== undefined ? String(item.code) : undefined,
      };
    });

  useEditorDiagnosticsStore.setState((state) => {
    const byTarget = new Map(state.byTarget);
    const targetMap = new Map(byTarget.get(targetKey) ?? []);
    if (items.length === 0) targetMap.delete(uri);
    else targetMap.set(uri, items);
    byTarget.set(targetKey, targetMap);
    return { byTarget };
  });
}

/** A server that stopped no longer says which of its problems are gone. */
export function clearLanguageDiagnostics(targetKey: string, language: LspLanguage): void {
  useEditorDiagnosticsStore.setState((state) => {
    const known = state.byTarget.get(targetKey);
    if (!known) return state;
    const left = [...known].filter(
      ([, [item]]) => item && detectLspLanguage(item.path) !== language,
    );
    return { byTarget: new Map(state.byTarget).set(targetKey, new Map(left)) };
  });
}

export function clearTargetDiagnostics(targetKey: string): void {
  useEditorDiagnosticsStore.setState((state) => {
    if (!state.byTarget.has(targetKey)) return state;
    const byTarget = new Map(state.byTarget);
    byTarget.delete(targetKey);
    return { byTarget };
  });
}

export function selectTargetDiagnostics(
  byTarget: ReadonlyMap<string, ReadonlyMap<string, readonly EditorDiagnosticItem[]>>,
  targetKey: string,
): EditorDiagnosticItem[] {
  const targetMap = byTarget.get(targetKey);
  if (!targetMap) return [];
  const all: EditorDiagnosticItem[] = [];
  for (const list of targetMap.values()) all.push(...list);
  all.sort((a, b) => {
    const sev = SEVERITY_ORDER[a.severity] - SEVERITY_ORDER[b.severity];
    if (sev !== 0) return sev;
    if (a.path !== b.path) return a.path.localeCompare(b.path);
    if (a.line !== b.line) return a.line - b.line;
    return a.column - b.column;
  });
  return all;
}
