import { engineRunId, runOnEngine, watchTurnItems, type EngineRunFile } from "@/features/agents";
import {
  buildStructuredTranscript,
  conversationIdFor,
  type AiInvocationEvent,
} from "@/features/agents/transcript";
import { hostLabel } from "@/features/remote-projects";
import { useSessionRegistry } from "@/features/sessions";
import type { OpenPage } from "@misty/work/runs/open_page";
import { hostOf, parseRemoteFolder } from "@misty/work/project/remote_folder";
import { choicesElsewhere } from "./elsewhere/choices_elsewhere";
import { runElsewhere } from "./elsewhere/run_elsewhere";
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
  /** The page the person has open beside this chat. */
  page?: OpenPage;
  onStarted?: () => void;
  /** The chat goes on by itself, so nobody typed this. */
  byItself?: boolean;
}

export const runKey = (workspaceId: string, turn: string) => `workspace-${workspaceId}-${turn}`;

/**
 * What an agent's computer calls a conversation. UI keys can include colons or long runtime addresses, and the
 * engine uses this as a single folder name. Valid IDs stay as they are.
 */
export async function nativeSessionId(
  session: Pick<RunnableSession, "account" | "workspaceId" | "conversationId">,
): Promise<string> {
  const { account, workspaceId, conversationId } = session;
  return /^[A-Za-z0-9_-]{1,128}$/.test(conversationId)
    ? conversationId
    : conversationIdFor(account, JSON.stringify(["workspace", workspaceId, conversationId]));
}

/**
 * Resolves the target computer for a turn. Ordinary chats move freely across the owner's
 * computers; when a turn switches computers, we update `activeDeviceId` and bring recent messages along.
 */
function computerOf({ folder, registrySessionId }: RunnableSession) {
  const there = parseRemoteFolder(folder);
  const { sessionsById, upsertSession } = useSessionRegistry.getState();
  const chat = registrySessionId ? sessionsById?.[registrySessionId] : undefined;
  const targetHost = hostOf(folder);
  if (chat && chat.activeDeviceId !== targetHost) {
    upsertSession({
      ...chat,
      activeDeviceId: targetHost,
      activeDeviceName: targetHost === "local" ? "This computer" : hostLabel(targetHost),
    });
  }
  return there;
}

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
    // It would wait there as something the owner typed.
    if (options.byItself) return { ok: false, error: "The agent is still working." };
    store.enqueuePrompt(conversationId, trimmed, account, options.files, options.page);
    return { ok: true };
  }

  const provisionalRunId = makeSessionItemId("wrun");
  let currentRunId = provisionalRunId;
  const history = (existing?.runs ?? [])
    .filter((r) => r.status === "completed" || r.status === "canceled")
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
        reply: reply || (r.status === "canceled" ? "(Stopped before finishing)" : undefined),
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
    ...(options.byItself ? { by_itself: true } : {}),
  });
  syncRegistryStatus(registrySessionId, "working", "");

  try {
    if (typeof watchTurnItems === "function") watchTurnItems();
  } catch {
    // Non-Tauri test environments may not support webview event listeners.
  }

  try {
    const nativeId = await nativeSessionId(session);
    const active =
      useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
    if (active !== provisionalRunId) return { ok: false, error: "Stopped." };
    const key = runKey(workspaceId, options.turn ?? provisionalRunId);
    const onStarted = (startedRunId: string) => {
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
    };
    // Use the engine's replay-aware stream for both text and tool events.
    const onEvent = (event: AiInvocationEvent) => {
      const active =
        useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
      if (active !== currentRunId) return;
      handleInvocationEvent(conversationId, currentRunId, event, account, registrySessionId);
    };
    const there = computerOf(session);
    let result: { text: string; error?: string };
    if (there) {
      const runId = await engineRunId(key);
      // The turn is saved from here on, so a reload finds it again while that computer is asked.
      onStarted(runId);
      result = await runElsewhere({
        folder: there,
        session: nativeId,
        runId,
        engine,
        prompt: trimmed,
        files: options.files,
        choices: () => choicesElsewhere(there.hostId, engine, account, nativeId),
        onEvent,
      });
    } else
      result = await runOnEngine({
        prompt: trimmed,
        key,
        session: nativeId,
        conversationId: nativeId,
        workspaceFolder: folder || undefined,
        spaceId: spaceId || undefined,
        agent: { id: agentId, engine },
        history: history.length ? history : undefined,
        files: options.files,
        page: options.page,
        onStarted,
        onEvent,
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
      void runPrompt(session, nextQueued.text, { files: nextQueued.files, page: nextQueued.page });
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
