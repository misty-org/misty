import { listen } from "@tauri-apps/api/event";
import { notify } from "@misty-ui/desktop";
import type { BlockForm, BlockLog, RunStatus, RunTrigger, Workflow } from "@misty/agent-kit/workflows";
import type { RunQuestion } from "@misty/agent-kit/build/triggers";
import { invoke } from "@api/native/invoke";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";

/** Asks the background program, which has the workflows and runs them. */
export async function askHost<T = unknown>(
  what: string,
  rest: Record<string, unknown> = {},
): Promise<T> {
  if (!hasTauriInternals()) throw new Error("Automations run in the Misty app.");
  return JSON.parse(
    await invoke<string>("host_workflows", { asked: JSON.stringify({ do: what, ...rest }) }),
  ) as T;
}

/** Does something for a click, and says so when it can't. */
export async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  try {
    return await work();
  } catch (error) {
    notify({ message: errorText(error), tone: "error" });
    return undefined;
  }
}

export type WorkflowEvent =
  | { kind: "run"; run: Run }
  | { kind: "step"; run: string; step: BlockLog }
  | { kind: "changed"; what: string }
  | { kind: "saved"; id: string; updatedAt: number; by?: string };

export function onWorkflowEvent(hear: (event: WorkflowEvent) => void): () => void {
  if (!hasTauriInternals()) return () => undefined;
  const stop = listen<string>("misty://workflows", ({ payload }) =>
    hear(JSON.parse(payload) as WorkflowEvent),
  );
  return () => void stop.then((unlisten) => unlisten());
}

export interface WorkflowRow {
  id: string;
  folderId: string | null;
  name: string;
  description: string;
  /** The version its schedules, its chat and other workflows use. */
  live: number | null;
  newest: number | null;
  updatedAt: number;
  nextRunAt: number | null;
  /** It is live but starts nothing by itself until the person goes on with it. */
  paused: boolean;
  /** The types of its blocks that wait for something to happen. */
  listens: string[];
  /** Why one of them can't listen right now. */
  trouble: string | null;
}

export interface Folder {
  id: string;
  name: string;
}

export interface Run {
  id: string;
  workflowId: string;
  workflowName: string;
  version: number | null;
  trigger: RunTrigger;
  status: RunStatus;
  error: string | null;
  startedAt: number;
  endedAt: number | null;
  conversation: string | null;
  /** The Build chats it started. */
  chats: string[];
  /** How many answers it waits for from the person. */
  asks: number;
  /** What happened that started it. */
  event: string | null;
}

export type Question = RunQuestion;

export interface RunDetails extends Run {
  input?: Record<string, unknown>;
  output?: unknown;
  steps: BlockLog[];
  questions: Question[];
  /** The workflow as it was when it ran. */
  snapshot?: Workflow | null;
}

export interface Version {
  number: number;
  name: string;
  createdAt: number;
  live: boolean;
}

export interface AgentChoice {
  id: string;
  name: string;
}

export interface Account {
  id: string;
  service: string;
  name: string;
}

export interface TableColumn {
  name: string;
  type: "text" | "number" | "boolean" | "json";
}

export interface TableInfo {
  id: string;
  name: string;
  columns: TableColumn[];
  rows: number;
  createdAt: number;
  updatedAt: number;
}

export interface KnowledgeBase {
  id: string;
  name: string;
  description: string;
  documents: number;
  createdAt: number;
  updatedAt: number;
}

export interface StoredFile {
  id: string;
  name: string;
  size: number;
  createdAt: number;
  updatedAt: number;
}

export interface RunOptions {
  id: string;
  live?: boolean;
  input?: Record<string, unknown>;
  from?: string;
  until?: string;
  trigger?: RunTrigger;
  conversation?: string;
  /** Goes on from this block, with what the blocks before it answered in the run named. */
  again?: string;
  run?: string;
}

export const startRun = (options: RunOptions) => askHost<Run>("run", { ...options });

const forms = new Map<string, Promise<BlockForm>>();

/** A service's fields. They come out of the bundled catalogue once. */
export function serviceForm(type: string): Promise<BlockForm> {
  let form = forms.get(type);
  if (!form) {
    form = askHost<{ json: string }>("service", { type }).then(
      ({ json }) => JSON.parse(json) as BlockForm,
    );
    form.catch(() => forms.delete(type));
    forms.set(type, form);
  }
  return form;
}

export const readWorkflow = (id: string) => askHost<Workflow>("get", { id });

export async function addFile(file: File): Promise<void> {
  const part = 900_000;
  let name = file.name;
  for (let from = 0; from === 0 || from < file.size; from += part) {
    const bytes = new Uint8Array(await file.slice(from, from + part).arrayBuffer());
    let binary = "";
    for (let at = 0; at < bytes.length; at += 32_768)
      binary += String.fromCharCode(...bytes.subarray(at, at + 32_768));
    const made = await askHost<{ name?: string }>("file.add", {
      name,
      base64: btoa(binary),
      more: from > 0,
    });
    name = made.name ?? name;
  }
}
