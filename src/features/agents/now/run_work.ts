import { create } from "zustand";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_event_types";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import type { Item } from "@/features/agents/turns/turn_item_types";
import { isStep, stepToProgress } from "@/features/agents/turns/turn_items";

export const claimIdleMs = 30 * 60 * 1000;
const maxClaimedFiles = 5;

export interface RunWork {
  tool: string;
  at: number;
  writes: Record<string, number>;
}

const writeTools =
  /^(edit|write|multiedit|notebookedit|apply_patch|patch|str_replace|create_file|file\.(write|edit|create|move|rename|delete)|fs_write|replace)/i;

export function writesFile(toolName: string): boolean {
  const name = toolName.replace(/^mcp__[^_]+__/, "");
  return writeTools.test(name) || /(^|[._-])(edit|write|patch)([._-]|$)/i.test(name);
}

const ended = new Set(["invocation.completed", "invocation.failed", "invocation.canceled"]);

function itemPath(item: Item): string | undefined {
  if (item.type === "file_change" || item.type === "file_read") return item.path;
  if (item.type !== "tool") return undefined;
  const input = (item.input ?? {}) as {
    file_path?: unknown;
    notebook_path?: unknown;
    path?: unknown;
  };
  const path = input.file_path ?? input.notebook_path ?? input.path;
  return typeof path === "string" && path ? path : undefined;
}

function stepOf(event: AiInvocationEvent): { tool: string; path?: string } | undefined {
  if (event.type === "tool.started") return { tool: event.toolName, path: event.path };
  if (event.type !== "engine.items" || event.output.type !== "item_upserted") return undefined;
  const item = event.output.data;
  if (!isStep(item) || item.parentId) return undefined;
  const step = stepToProgress(item);
  return step ? { tool: step.name, path: itemPath(item) } : undefined;
}

export function nextRunWork(
  known: RunWork | undefined,
  event: AiInvocationEvent,
  now: number,
): RunWork | undefined {
  if (ended.has(event.type)) return undefined;
  const work: RunWork = known ? { ...known, at: now } : { tool: "", at: now, writes: {} };
  const step = stepOf(event);
  if (step) {
    work.tool = step.tool;
    if (step.path && writesFile(step.tool)) work.writes = { ...work.writes, [step.path]: now };
  }
  return work;
}

export function relativeToFolders(path: string, folders: readonly string[]): string | undefined {
  const clean = path.replace(/\\/g, "/");
  if (!clean.startsWith("/") && !/^[a-z]:\//i.test(clean)) {
    const rel = clean.replace(/^\.\//, "");
    return rel && !rel.split("/").includes("..") ? rel : undefined;
  }
  for (const folder of folders) {
    const root = folder.replace(/\\/g, "/").replace(/\/+$/, "");
    if (clean.startsWith(`${root}/`)) return clean.slice(root.length + 1);
  }
  return undefined;
}

export function claimedFiles(
  work: RunWork | undefined,
  folders: readonly string[],
  now: number,
): string[] {
  if (!work || now - work.at > claimIdleMs) return [];
  const files: string[] = [];
  for (const [path] of Object.entries(work.writes).sort((a, b) => b[1] - a[1])) {
    const rel = relativeToFolders(path, folders);
    if (rel && !files.includes(rel)) files.push(rel);
    if (files.length === maxClaimedFiles) break;
  }
  return files;
}

export const useRunWork = create<{ runs: Record<string, RunWork> }>(() => ({ runs: {} }));

let watching = false;

export function followRunWork(): void {
  if (watching) return;
  watching = true;
  watchAllRunEvents((runId, event) => {
    const runs = useRunWork.getState().runs;
    const known = runs[runId];
    const work = nextRunWork(known, event, Date.now());
    if (work === known) return;
    const next = { ...runs };
    if (work) next[runId] = work;
    else delete next[runId];
    useRunWork.setState({ runs: next });
  });
}
