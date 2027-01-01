import {
  aiSurfaceAPI,
  engineRunId,
  sendToEngine,
  watchTurnItems,
  type EngineRunFile,
} from "@features/agents";
import { apiRequest } from "@api/client/request";
import { spaceWindow } from "@app/windows";
import {
  buildStructuredTranscript,
  conversationIdFor,
  threads,
  type AiInvocationEvent,
} from "@features/agents/transcript";
import { hostLabel } from "@features/agents/remote-projects";
import { useSessionRegistry } from "@features/agents/sessions";
import { isBuddyWorkspace } from "@features/agents/page-agents/pageWorkspace";
import { notify } from "@misty-ui/desktop";
import { expandWorkflowSkillPrompt } from "@misty/agent-kit/composer/workflowSkills";
import type { OpenPage } from "@misty/agent-kit/runs/openPage";
import { stopRunFamily } from "@misty/agent-kit/runs/ownerRuns";
import { parseRemoteFolder, type RemoteFolder } from "@misty/core/project/remoteFolder";
import { failureText } from "@features/build/worktrees";
import { choicesElsewhere } from "./elsewhere/choicesElsewhere";
import {
  buildCarriedHistoryBlock,
  deviceHandoffs,
  isLocalDeviceId,
  markDeviceHandoffCarried,
  publishConversationForMove,
  resolveLocalFolderForContinueHere,
  resolveRemoteFolderOnHost,
  resolveTargetDeviceChoice,
  toExecutionHostId,
  type TargetComputerResolution,
} from "./elsewhere/deviceHandoff";
import { placeOfRun, runElsewhere, stopElsewhere } from "./elsewhere/runElsewhere";
import {
  applyQueuedTurnSettings,
  diffTurnSettings,
  readCurrentTurnSettings,
  type QueuedTurnSettings,
} from "./queuedPromptSettings";
import { handleInvocationEvent, syncRegistryStatus } from "./sessionEvents";
import { hostKeeps } from "./sessionSaving";
import {
  makeSessionItemId,
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
  type PersonalQueuedPrompt,
} from "./workspaceStructuredSessionStore";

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
  /** Explicit target computer chosen for this conversation, when overridden from the folder host. */
  targetDeviceId?: string;
  /** Desktop scope used to resolve linked folders when continuing on another computer. */
  scope?: string;
}

export interface PromptOptions {
  /** Names the turn, so the same request never runs twice. */
  turn?: string;
  files?: PersonalQueuedPrompt["files"];
  /** The page the person has open beside this chat. */
  page?: OpenPage;
  onStarted?: () => void;
  /** Explicit settings snapshot to apply for this turn (e.g. from a queued prompt). */
  settings?: QueuedTurnSettings;
  /** Skip the settings-change confirmation dialog when the user has already chosen. */
  bypassSettingsWarning?: boolean;
  /** Explicitly request steering into the running turn (e.g. Cmd/Ctrl+Enter). */
  steerNow?: boolean;
  /** Restores the composer's cleared draft/files if a settings-change warning is canceled. */
  onRestoreDraft?: () => void;
}

/** Live session queue actions registered by `useWorkspaceStructuredSession` for `WorkspacePromptQueue`. */
export interface SessionQueueActions {
  steerItem(text: string, itemId: string): Promise<boolean>;
  cancelSteer(itemId: string): void;
  sendQueuedItem(itemId: string): Promise<boolean>;
}

const sessionQueueActions = new Map<string, SessionQueueActions>();
const sessionQueueListeners = new Set<() => void>();

function notifySessionQueueListeners() {
  for (const listener of sessionQueueListeners) listener();
}

export function subscribeSessionQueueActions(listener: () => void): () => void {
  sessionQueueListeners.add(listener);
  return () => {
    sessionQueueListeners.delete(listener);
  };
}

export function registerSessionQueueActions(
  conversationId: string,
  actions: SessionQueueActions,
): () => void {
  sessionQueueActions.set(conversationId, actions);
  notifySessionQueueListeners();
  return () => {
    if (sessionQueueActions.get(conversationId) === actions) {
      sessionQueueActions.delete(conversationId);
      notifySessionQueueListeners();
    }
  };
}

export function getSessionQueueActions(conversationId: string): SessionQueueActions | undefined {
  return sessionQueueActions.get(conversationId);
}

const COMPOSER_STEER_WINDOW_MS = 350;
let composerSteerShortcutAt = 0;

/** Records that the user pressed Cmd/Ctrl+Enter in the composer to steer the active turn. */
export function markComposerSteerShortcut() {
  composerSteerShortcutAt = Date.now();
}

/** Consumes the one-shot composer Cmd/Ctrl+Enter steer flag if pressed just before submit. */
export function consumeComposerSteerShortcut(): boolean {
  const fresh =
    composerSteerShortcutAt > 0 && Date.now() - composerSteerShortcutAt <= COMPOSER_STEER_WINDOW_MS;
  composerSteerShortcutAt = 0;
  return fresh;
}

/** Cleanly stops the active run for a conversation, returning false if a remote host could not confirm stop. */
export async function stopActiveRun({
  conversationId,
  folder,
  registrySessionId,
}: {
  conversationId: string;
  folder?: string;
  registrySessionId?: string;
}): Promise<boolean> {
  const currentActive =
    useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
  if (!currentActive) return true;
  const elsewhere = Boolean(parseRemoteFolder(folder)) || Boolean(placeOfRun(currentActive));
  void stopRunFamily(apiRequest, currentActive).catch(() => undefined);
  if (elsewhere) {
    try {
      await stopElsewhere(currentActive);
    } catch (error) {
      // It may still be working there, so it isn't shown as stopped.
      notify({ tone: "error", message: failureText(error) });
      return false;
    }
    const now = useWorkspaceStructuredSessionStore.getState().sessions[conversationId];
    if (now?.activeRunId !== currentActive) return true;
  } else {
    await aiSurfaceAPI?.cancelInvocation?.(currentActive).catch(() => undefined);
  }
  runStreamedLength.delete(currentActive);
  useWorkspaceStructuredSessionStore
    .getState()
    .appendEvent(
      conversationId,
      currentActive,
      "canceled",
      {},
      { status: "canceled", clearActive: true },
    );
  syncRegistryStatus(registrySessionId, "idle", "");
  return true;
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
 * Resolves the target computer for a turn. Respects an explicit device pick (from
 * `WorkspaceDeviceMenu` / `sessions_switch_device`) instead of resetting back to `hostOf(folder)`,
 * and updates `activeDeviceId` in the session registry to match the resolved execution computer.
 */
function computerOf(session: RunnableSession): TargetComputerResolution {
  const resolution = resolveTargetDeviceChoice({
    conversationId: session.conversationId,
    registrySessionId: session.registrySessionId,
    folder: session.folder,
    targetDeviceId: session.targetDeviceId,
    scope: session.scope,
  });
  const { sessionsById, upsertSession } = useSessionRegistry.getState();
  const chat = session.registrySessionId ? sessionsById?.[session.registrySessionId] : undefined;
  const currentActiveHost = chat
    ? toExecutionHostId(chat.activeDeviceId, resolution.currentDeviceId)
    : undefined;
  if (chat && currentActiveHost !== resolution.targetHost) {
    upsertSession({
      ...chat,
      activeDeviceId: resolution.targetHost,
      activeDeviceName:
        resolution.targetHost === "local" ? "This computer" : hostLabel(resolution.targetHost),
    });
  }
  return resolution;
}

/** Leaves out files whose content couldn't be kept over a reload. */
function filesThatAreHere(
  files: PersonalQueuedPrompt["files"] | undefined,
): EngineRunFile[] | undefined {
  if (!files?.length) return undefined;
  const valid = files.filter((file): file is EngineRunFile => Boolean(file.dataUrl));
  if (valid.length < files.length)
    notify({
      message: "A large attachment from before reload couldn’t be restored and was skipped.",
    });
  return valid.length ? valid : undefined;
}

const shownFiles = (files: readonly EngineRunFile[] | undefined) =>
  files?.map(({ name, mimeType, dataUrl }) => ({
    name,
    mime: mimeType,
    size: Math.floor(((dataUrl.length - dataUrl.indexOf(",") - 1) * 3) / 4),
  }));

const spaceOf = ({ spaceId }: RunnableSession) => spaceId ?? spaceWindow().spaceId ?? undefined;

/** The folder on this computer that a conversation works in. */
const folderHere = async (session: RunnableSession) =>
  parseRemoteFolder(session.folder)
    ? resolveLocalFolderForContinueHere({
        account: session.account,
        scope: session.scope,
        conversationId: session.conversationId,
        registrySessionId: session.registrySessionId,
        folder: session.folder,
      })
    : session.folder || undefined;

const localRequest = (
  session: RunnableSession,
  key: string,
  nativeId: string,
  workspaceFolder: string | undefined,
  engine: string,
) => ({
  key,
  session: nativeId,
  conversationId: nativeId,
  buddyChat: isBuddyWorkspace(session.workspaceId) || undefined,
  workspaceFolder,
  spaceId: session.spaceId || undefined,
  agent: { id: session.agentId, engine },
});

interface Queued {
  ok: boolean;
  error?: string;
  /** Its ticket on this computer. */
  id?: string;
}

/** Puts a message in this computer's queue, behind the turn that runs now. */
export async function queueHere(
  session: RunnableSession,
  text: string,
  options: Pick<PromptOptions, "files" | "page" | "settings" | "onStarted">,
): Promise<Queued> {
  const { conversationId, account, workspaceId, folder } = session;
  const engine = options.settings?.engine || session.engine;
  const files = filesThatAreHere(options.files);
  const key = runKey(workspaceId, makeSessionItemId("q"));
  const id = await engineRunId(key);
  const store = useWorkspaceStructuredSessionStore.getState();
  store.showWaiting(conversationId, [
    {
      id,
      text,
      position: Number.MAX_SAFE_INTEGER,
      files,
      ownerUserId: account,
      createdAt: Date.now(),
      deliveryState: "queued",
      settings: options.settings,
    },
  ]);
  try {
    await sendToEngine({
      ...localRequest(
        session,
        key,
        await nativeSessionId(session),
        await folderHere(session),
        engine,
      ),
      prompt: expandWorkflowSkillPrompt(text, { spaceId: spaceOf(session), folderPath: folder }),
      files,
      shownFiles: shownFiles(files),
      turnSettings: options.settings,
      images: options.page?.image ? [options.page.image] : undefined,
      page: options.page,
    });
    options.onStarted?.();
    return { ok: true, id };
  } catch (cause) {
    store.cancelQueuedPrompt(conversationId, id, account);
    return { ok: false, error: failureText(cause) };
  }
}

/** What a message says after it was changed while it waits, with its workflow skills written out. */
export const changeWaiting = (
  session: Pick<RunnableSession, "spaceId" | "folder">,
  id: string,
  text: string,
) =>
  threads.change(
    id,
    expandWorkflowSkillPrompt(text, {
      spaceId: session.spaceId ?? spaceWindow().spaceId ?? undefined,
      folderPath: session.folder,
    }),
  );

/** Runs a request in a conversation, or puts it in line when the agent is still working. */
export async function runPrompt(
  session: RunnableSession,
  text: string,
  options: PromptOptions = {},
): Promise<{ ok: boolean; error?: string }> {
  const trimmed = text.trim();
  if (!trimmed) return { ok: false };
  const { conversationId, workspaceId, title, folder, account, engine, registrySessionId } =
    session;
  const store = useWorkspaceStructuredSessionStore.getState();
  const existing = store.sessions[conversationId];
  if (existing?.activeRunId) {
    const here = computerOf(session).targetHost === "local";
    const queue = async (settings: QueuedTurnSettings): Promise<Queued> => {
      if (here) return queueHere(session, trimmed, { ...options, settings });
      store.enqueuePrompt(conversationId, trimmed, account, options.files, options.page, {
        deliveryState: "queued",
        settings,
      });
      return { ok: true };
    };
    const steerRequested = Boolean(options.steerNow || consumeComposerSteerShortcut());
    const nextSettings = options.settings ?? readCurrentTurnSettings(conversationId, engine);
    const changes = options.bypassSettingsWarning
      ? []
      : diffTurnSettings(existing.activeTurnSettings, nextSettings);

    if (changes.length > 0) {
      const fromSettings = existing.activeTurnSettings ?? {};
      store.setPendingSettingsWarning(conversationId, {
        id: makeSessionItemId("warn"),
        conversationId,
        prompt: trimmed,
        files: options.files,
        page: options.page,
        intent: steerRequested ? "steer" : "queue",
        fromSettings,
        toSettings: nextSettings,
        changes,
        onKeepQueued: () => {
          const latest = useWorkspaceStructuredSessionStore.getState();
          latest.setPendingSettingsWarning(conversationId, null);
          if (latest.sessions[conversationId]?.activeRunId) {
            void queue(nextSettings).then(({ ok, error }) => {
              if (!ok && error) notify({ tone: "error", message: error });
            });
          } else {
            void runPrompt({ ...session, engine: nextSettings.engine || session.engine }, trimmed, {
              files: options.files,
              page: options.page,
              settings: nextSettings,
              bypassSettingsWarning: true,
            });
          }
        },
        onEndTurnAndSend: async () => {
          useWorkspaceStructuredSessionStore
            .getState()
            .setPendingSettingsWarning(conversationId, null);
          const stopped = await stopActiveRun({
            conversationId,
            folder,
            registrySessionId,
          });
          if (!stopped) return;
          await applyQueuedTurnSettings(account, conversationId, nextSettings);
          const outcome = await runPrompt(
            { ...session, engine: nextSettings.engine || session.engine },
            trimmed,
            {
              files: options.files,
              page: options.page,
              settings: nextSettings,
              bypassSettingsWarning: true,
            },
          );
          if (!outcome.ok && outcome.error) {
            notify({ tone: "error", message: outcome.error });
          }
        },
        onRestoreDraft: options.onRestoreDraft,
        onCancel: () => {
          useWorkspaceStructuredSessionStore
            .getState()
            .setPendingSettingsWarning(conversationId, null);
          options.onRestoreDraft?.();
        },
      });
      return { ok: true };
    }

    if (steerRequested) {
      const actions = getSessionQueueActions(conversationId);
      if (here) {
        // It is saved in the queue first, so it runs next when the agent can't take it now.
        const { id, ...queued } = await queue(nextSettings);
        if (id) void actions?.steerItem(trimmed, id);
        return queued;
      }
      const item = store.enqueuePrompt(
        conversationId,
        trimmed,
        account,
        options.files,
        options.page,
        {
          deliveryState: actions ? "steering" : "queued",
          settings: nextSettings,
        },
      );
      if (actions) {
        void actions.steerItem(trimmed, item.id);
      }
      return { ok: true };
    }

    return queue(nextSettings);
  }
  // Clear any stale one-shot steer shortcut when no turn is active.
  consumeComposerSteerShortcut();

  if (options.settings) {
    await applyQueuedTurnSettings(account, conversationId, options.settings);
  }
  const effectiveEngine = options.settings?.engine || engine;
  const turnSettings = options.settings ?? readCurrentTurnSettings(conversationId, effectiveEngine);

  // Filter out any attachment stubs whose oversized payload couldn't be persisted across reload.
  const usableFiles = filesThatAreHere(options.files);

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

  const promptToSend = expandWorkflowSkillPrompt(trimmed, {
    spaceId: spaceOf(session),
    folderPath: folder,
  });

  const targetResolution = computerOf(session);
  const previousTurnDevice = existing?.runs.at(-1)?.run.device_id;

  store.startRun(
    conversationId,
    {
      id: provisionalRunId,
      owner_user_id: account,
      actor_kind: "human",
      session_id: conversationId,
      workspace_id: workspaceId,
      device_id: targetResolution.runDeviceId,
      prompt: promptToSend,
      files: shownFiles(usableFiles),
      created_at: new Date().toISOString(),
    },
    turnSettings,
  );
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
        { provider: effectiveEngine || "claude" },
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

    const handoffKey = registrySessionId || conversationId;
    const handoff = deviceHandoffs.get(handoffKey);
    const movedComputers = Boolean(
      (handoff &&
        !handoff.carriedAt &&
        toExecutionHostId(handoff.toDeviceId, targetResolution.currentDeviceId) ===
          targetResolution.targetHost) ||
      (previousTurnDevice &&
        toExecutionHostId(previousTurnDevice, targetResolution.currentDeviceId) !==
          targetResolution.targetHost),
    );

    if (targetResolution.targetHost === "local") {
      const runId = await engineRunId(key);
      // The host saves the turn and says how it goes, so `followThreads` shows it from here on.
      hostKeeps(runId);
      store.rekeyRun(conversationId, currentRunId, runId);
      currentRunId = runId;
      const localFolder = await folderHere(session);
      if (
        handoff &&
        !handoff.carriedAt &&
        isLocalDeviceId(handoff.toDeviceId, targetResolution.currentDeviceId)
      ) {
        markDeviceHandoffCarried(handoffKey, localFolder);
      }
      await sendToEngine({
        ...localRequest(session, key, nativeId, localFolder, effectiveEngine),
        prompt: promptToSend,
        history: history.length ? history : undefined,
        ...(movedComputers && history.length > 0 ? { fresh: true } : {}),
        files: usableFiles,
        shownFiles: shownFiles(usableFiles),
        turnSettings,
        images: options.page?.image ? [options.page.image] : undefined,
        page: options.page,
      });
      options.onStarted?.();
      return { ok: true };
    }

    // Re-verify reachability, remote control, and authorized folder on the chosen computer.
    // Never silently fall back to local or any other computer.
    const there: RemoteFolder =
      !targetResolution.explicit &&
      parseRemoteFolder(folder)?.hostId === targetResolution.targetHost
        ? parseRemoteFolder(folder)!
        : await resolveRemoteFolderOnHost(targetResolution.targetHost, {
            conversationId,
            registrySessionId,
            folder,
          });

    let carriedHistory: string | undefined;
    if (movedComputers && history.length > 0) {
      if (there.kind === "device") {
        await publishConversationForMove({
          account,
          conversationId: nativeId,
          workspaceId,
          engine: effectiveEngine,
          title,
          targetDeviceId: targetResolution.runDeviceId,
          turns: existing?.runs ?? [],
        });
      }
      carriedHistory = buildCarriedHistoryBlock(history);
    }

    const runId = await engineRunId(key);
    // The turn is saved from here on, so a reload finds it again while that computer is asked.
    onStarted(runId);
    if (handoff && !handoff.carriedAt) {
      markDeviceHandoffCarried(handoffKey, there.path);
    }
    const result = await runElsewhere({
      folder: there,
      session: nativeId,
      runId,
      engine: effectiveEngine,
      prompt: promptToSend,
      carriedHistory,
      ...(movedComputers ? { resetSession: true } : {}),
      files: usableFiles,
      choices: () => choicesElsewhere(there.hostId, effectiveEngine, account, nativeId),
      onEvent,
    });

    runStreamedLength.delete(currentRunId);
    const latestSession = useWorkspaceStructuredSessionStore.getState().sessions[conversationId];
    const latestRun = latestSession?.runs.find((r) => r.run.id === currentRunId);
    const currentActive = latestSession?.activeRunId ?? null;
    const supersededByNewerRun = Boolean(currentActive && currentActive !== currentRunId);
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
      if (!supersededByNewerRun) {
        syncRegistryStatus(
          registrySessionId,
          canceled ? "idle" : "needs_you",
          canceled ? "" : result.error,
        );
      }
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
    if (!supersededByNewerRun) {
      syncRegistryStatus(registrySessionId, "idle", "");
    }

    // Automatically run the next personal queued prompt when the current run succeeds
    // and was not already superseded (e.g. via "End turn & send").
    if (!supersededByNewerRun) {
      const nextQueued = useWorkspaceStructuredSessionStore
        .getState()
        .popNextQueuedPrompt(conversationId, account);
      if (nextQueued) {
        const nextEngine = nextQueued.settings?.engine || session.engine;
        void runPrompt({ ...session, engine: nextEngine }, nextQueued.text, {
          files: nextQueued.files,
          page: nextQueued.page,
          settings: nextQueued.settings,
          bypassSettingsWarning: true,
        });
      }
    }
    return { ok: true };
  } catch (cause) {
    runStreamedLength.delete(currentRunId);
    const message = cause instanceof Error ? cause.message : String(cause);
    const latestActive =
      useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId ?? null;
    const superseded = Boolean(latestActive && latestActive !== currentRunId);
    store.appendEvent(
      conversationId,
      currentRunId,
      "failed",
      { error: message },
      { status: "failed", clearActive: true, error: message },
    );
    if (!superseded) {
      syncRegistryStatus(registrySessionId, "needs_you", message);
    }
    return { ok: false, error: message };
  }
}
