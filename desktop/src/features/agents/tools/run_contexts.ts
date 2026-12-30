import type { WorkerPlacement } from "./orchestration/contract";
import {
  recordedSelection,
  sameWorkerSelection,
  selectedWorkerRef,
} from "./orchestration/worker_selection";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";
import { invoke } from "@/native/invoke";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { hasTauriInternals } from "@/shared/platform/tauri";

const scope = "device:agent-run-contexts";
const entryLifetimeMs = 24 * 3_600_000;

export interface RunEntry {
  runId: string;
  agentId: string;
  taskId: string;
  windowLabel: string;
  toolsWindowLabel?: string;
  conversationId: string;
  spaceId: string;
  executionMode: string;
  /** Effective local engine after profile and composer selection. */
  engineId?: string;
  nestedWorkerMaxDepth?: number;
  workerWorktree?: WorkerPlacement;
  workerRepo?: string;
  workerBaseBranch?: string;
  modelId?: string;
  permissionMode: string;
  collaborationMode: string;
  account: string;
  parentRunId?: string;
  notebookKey?: string;
  updatedAt: number;
}

interface Stored {
  version: 1;
  runs: Record<string, RunEntry>;
}

interface Snapshot {
  revision: number;
  state: Partial<Stored> | null;
}

const snapshot = () => invoke<Snapshot>("settings_session_state", { scope });

async function change(update: (runs: Record<string, RunEntry>) => void) {
  for (let attempt = 0; ; attempt++) {
    const { revision, state } = await snapshot();
    const runs = { ...state?.runs };
    const oldest = Date.now() - entryLifetimeMs;
    for (const [id, entry] of Object.entries(runs)) {
      if (entry.updatedAt < oldest) delete runs[id];
    }
    update(runs);
    try {
      await invoke("settings_session_commit", {
        scope,
        revision,
        document: { version: 1, runs } satisfies Stored,
      });
      return;
    } catch (error) {
      if (attempt >= 8 || !String(error).includes("SETTINGS_REVISION_CONFLICT")) throw error;
    }
  }
}

type RunOwnership = Pick<
  RunEntry,
  "account" | "parentRunId" | "notebookKey" | "engineId" | "nestedWorkerMaxDepth" | "modelId"
>;

export async function rememberRun(
  runId: string,
  conversationId: string | undefined,
  request: AiInvocationRequest,
  ownership: RunOwnership = { account: "" },
) {
  const now = Date.now();
  // Space tools belong to the originating Space window. This is never a screen grant.
  const toolsWindowLabel =
    request.windowLabel ||
    (request.spaceId && hasTauriInternals() ? getCurrentWebview().label : "");
  await change((runs) => {
    const earlier = runs[runId];
    const target = request.delegationTarget;
    if (
      earlier &&
      (selectedWorkerRef(recordedSelection(earlier)) || (target && selectedWorkerRef(target))) &&
      !sameWorkerSelection(recordedSelection(earlier), target ?? {})
    ) {
      throw new Error("This worker already belongs to a different repository or branch.");
    }
    runs[runId] = {
      runId,
      agentId: request.agentId ?? "",
      taskId: request.taskId ?? "",
      windowLabel: request.windowLabel ?? "",
      toolsWindowLabel,
      conversationId: conversationId ?? request.conversationId ?? "",
      spaceId: request.spaceId ?? "",
      executionMode: request.executionMode ?? "",
      permissionMode: request.permissionMode || "ask",
      collaborationMode: request.collaborationMode ?? "",
      ...(target?.worktree
        ? {
            workerWorktree: target.worktree,
            ...(target.repo !== undefined ? { workerRepo: target.repo } : {}),
            ...(target.baseBranch !== undefined ? { workerBaseBranch: target.baseBranch } : {}),
          }
        : {}),
      updatedAt: now,
      ...ownership,
    };
  });
}

export interface RunContextOfChat {
  account: string;
  conversationId: string;
  parentRunId?: string;
  notebookKey?: string;
}

// History and worker rosters read already-recorded contexts in one snapshot.
// Unlike a newly starting tool, a missing historical entry needs no retry.
export async function recordedRuns(ids: Iterable<string>): Promise<Map<string, RunEntry>> {
  const runs = (await snapshot()).state?.runs;
  const result = new Map<string, RunEntry>();
  for (const id of ids) {
    const entry = runs?.[id];
    if (entry && entry.runId === id) result.set(id, entry);
  }
  return result;
}

export async function loadRunEntry(runId: string): Promise<RunEntry | null> {
  const read = async () => (await snapshot().catch(() => null))?.state?.runs?.[runId] ?? null;
  const entry = await read();
  if (entry) return entry;
  await new Promise((done) => setTimeout(done, 1_000));
  return read();
}
