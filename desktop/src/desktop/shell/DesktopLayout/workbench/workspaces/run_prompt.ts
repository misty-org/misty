import { runOnEngine, watchTurnItems, type EngineRunFile } from "@/features/agents";
import { buildStructuredTranscript, conversationIdFor } from "@/features/agents/transcript";
import { handleInvocationEvent, syncRegistryStatus } from "./session_events";
import {
  makeSessionItemId,
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspace_structured_session_store";

/** A conversation this computer runs, and where its agent works. */
export interface RunnableSession {
  conversationId: string;
  workspaceId: string;
  title: string;
  folder?: string;
  spaceId?: string;
  account: string;
  agentId: string;
  engine: string;
  registrySessionId?: string;
}

export interface PromptOptions {
  /** Names the turn, so the same request never runs twice. */
  turn?: string;
  files?: EngineRunFile[];
  onStarted?: () => void;
}

export const runKey = (workspaceId: string, turn: string) => `workspace-${workspaceId}-${turn}`;

/** Runs a request in a conversation, or puts it in line when the agent is still working. */
export async function runPrompt(
  session: RunnableSession,
  text: string,
  options: PromptOptions = {},
): Promise<{ ok: boolean; error?: string }> {
  const trimmed = text.trim();
  if (!trimmed) return { ok: false };
  const {
    conversationId,
    workspaceId,
    title,
    folder,
    spaceId,
    account,
    agentId,
    engine,
    registrySessionId,
  } = session;
  const store = useWorkspaceStructuredSessionStore.getState();
  const existing = store.sessions[conversationId];
  if (existing?.activeRunId) {
    store.enqueuePrompt(conversationId, trimmed, account);
    return { ok: true };
  }

  const provisionalRunId = makeSessionItemId("wrun");
  let currentRunId = provisionalRunId;
  const history = (existing?.runs ?? [])
    .filter((r) => r.status === "completed")
    .map((r) => {
      const built = buildStructuredTranscript({
        sessionId: conversationId,
        title,
        viewerUserId: account,
        run: r.run,
        events: r.events,
      });
      const reply = built.conversation.messages.find((m) => m.role === "assistant")?.content;
      return {
        prompt: r.run.prompt,
        reply: reply || undefined,
        at: r.run.created_at ?? new Date().toISOString(),
      };
    });

  store.startRun(conversationId, {
    id: provisionalRunId,
    owner_user_id: account,
    actor_kind: "human",
    session_id: conversationId,
    workspace_id: workspaceId,
    prompt: trimmed,
    files: options.files?.map(({ name, mimeType, dataUrl }) => ({
      name,
      mime: mimeType,
      size: Math.floor(((dataUrl.length - dataUrl.indexOf(",") - 1) * 3) / 4),
    })),
    created_at: new Date().toISOString(),
  });
  syncRegistryStatus(registrySessionId, "working", "");

  try {
    if (typeof watchTurnItems === "function") watchTurnItems();
  } catch {
    // Non-Tauri test environments may not support webview event listeners.
  }

  try {
    // UI keys can include colons or long runtime addresses. The native engine
    // uses the conversation ID as a single folder name. Preserve valid IDs.
    const nativeId = /^[A-Za-z0-9_-]{1,128}$/.test(conversationId)
      ? conversationId
      : await conversationIdFor(
          account,
          JSON.stringify(["workspace", workspaceId, conversationId]),
        );
    const active =
      useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
    if (active !== provisionalRunId) return { ok: false, error: "Stopped." };
    const result = await runOnEngine({
      prompt: trimmed,
      key: runKey(workspaceId, options.turn ?? provisionalRunId),
      session: nativeId,
      conversationId: nativeId,
      workspaceFolder: folder || undefined,
      spaceId: spaceId || undefined,
      agent: { id: agentId, engine },
      history: history.length ? history : undefined,
      files: options.files,
      onStarted: (startedRunId) => {
        options.onStarted?.();
        if (startedRunId && startedRunId !== currentRunId) {
          store.rekeyRun(conversationId, currentRunId, startedRunId);
          currentRunId = startedRunId;
        }
        store.appendEvent(
          conversationId,
          currentRunId,
          "running",
          { provider: engine || "claude" },
          { status: "running" },
        );
      },
      // Use the engine's replay-aware stream for both text and tool events.
      onEvent: (event) => {
        const active =
          useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
        if (active !== currentRunId) return;
        handleInvocationEvent(conversationId, currentRunId, event, account, registrySessionId);
      },
    });

    runStreamedLength.delete(currentRunId);
    const latestRun = useWorkspaceStructuredSessionStore
      .getState()
      .sessions[conversationId]?.runs.find((r) => r.run.id === currentRunId);
    const alreadyTerminal =
      latestRun?.status === "completed" ||
      latestRun?.status === "failed" ||
      latestRun?.status === "canceled";

    if (result.error) {
      const canceled = result.error === "Stopped.";
      if (!alreadyTerminal) {
        store.appendEvent(
          conversationId,
          currentRunId,
          canceled ? "canceled" : "failed",
          canceled ? {} : { error: result.error },
          {
            status: canceled ? "canceled" : "failed",
            clearActive: true,
            error: canceled ? null : result.error,
          },
        );
      }
      syncRegistryStatus(
        registrySessionId,
        canceled ? "idle" : "needs_you",
        canceled ? "" : result.error,
      );
      return { ok: false, error: result.error };
    }

    if (!alreadyTerminal) {
      store.appendEvent(
        conversationId,
        currentRunId,
        "completed",
        { text: result.text },
        { status: "completed", clearActive: true, error: null },
      );
    }
    syncRegistryStatus(registrySessionId, "idle", "");

    // Automatically run the next personal queued prompt when the current run succeeds.
    const nextQueued = useWorkspaceStructuredSessionStore
      .getState()
      .popNextQueuedPrompt(conversationId, account);
    if (nextQueued) {
      void runPrompt(session, nextQueued.text);
    }
    return { ok: true };
  } catch (cause) {
    runStreamedLength.delete(currentRunId);
    const message = cause instanceof Error ? cause.message : String(cause);
    store.appendEvent(
      conversationId,
      currentRunId,
      "failed",
      { error: message },
      { status: "failed", clearActive: true, error: message },
    );
    syncRegistryStatus(registrySessionId, "needs_you", message);
    return { ok: false, error: message };
  }
}
