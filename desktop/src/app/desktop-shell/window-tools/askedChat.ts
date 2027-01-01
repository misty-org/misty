import { activeLayoutView, useWorkspaceStore } from "@app/windows";
import { loadRunEntry } from "@features/agents";
import {
  buildThreadPath,
  buildThreadRouteId,
  getBuildThread,
  type BuildThread,
} from "@features/build/buildThreads";
import { useWorkspaceStructuredSessionStore } from "@features/build/workspaces/workspaceStructuredSessionStore";
import { openPage } from "./openPage";
import type { Here } from "./windowTools";

export const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");

/** A helper's run leads to the chat that started it. */
const MOST_PARENTS = 4;

/** The Build thread whose agent, or a helper of it, makes this call. */
async function askingThread({ buildScope, runId }: Here): Promise<BuildThread | undefined> {
  const sessions = Object.values(useWorkspaceStructuredSessionStore.getState().sessions);
  const live = sessions.find(({ activeRunId }) => activeRunId === runId);
  if (live) return getBuildThread(buildScope, live.conversationId);
  let run: string | undefined = runId;
  for (let step = 0; run && step < MOST_PARENTS; step++) {
    const entry: Awaited<ReturnType<typeof loadRunEntry>> | undefined = await loadRunEntry(
      run,
    ).catch(() => undefined);
    const thread = entry && getBuildThread(buildScope, entry.conversationId);
    if (thread) return thread;
    run = entry?.parentRunId;
  }
  return undefined;
}

/** The thread a call names, or the one that asks. */
export async function threadOf(input: Record<string, unknown>, here: Here): Promise<BuildThread> {
  const named = text(input.threadId);
  const thread = named ? getBuildThread(here.buildScope, named) : await askingThread(here);
  if (thread) return thread;
  throw new Error(
    named
      ? `Build has no thread "${named}". Get IDs with build_list_threads.`
      : "This chat is not a thread of Build, so nothing is beside it. Name one with threadId, from build_list_threads.",
  );
}

/** The Build chat the owner has in front. */
export function threadInFront(scope: string): BuildThread | undefined {
  const id = buildThreadRouteId(activeLayoutView(useWorkspaceStore.getState().layout)?.route);
  return id ? getBuildThread(scope, id) : undefined;
}

export function showThread(thread: BuildThread, scope: string) {
  if (threadInFront(scope)?.id !== thread.id) openPage(buildThreadPath(thread.id), true, false);
}
