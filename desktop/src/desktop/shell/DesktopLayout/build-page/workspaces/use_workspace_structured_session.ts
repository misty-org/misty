import { useCallback, useEffect, useMemo, useRef } from "react";
import type { OpenPage } from "@misty/work/runs/open_page";
import { turnIsOver } from "@misty/work/conversation/saved_turns";
import { turnsConversation } from "@misty/work/conversation/turns_conversation";
import { notify } from "@misty/ui";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import type { EngineRunFile } from "@/features/agents";
import {
  answerHere,
  type ApprovalDecision,
  baseTurnItems,
  seedTurnItems,
  threads,
} from "@/features/agents/transcript";
import type { AgentProfile } from "@/shared/schemas";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { questionsElsewhere } from "./elsewhere/answers_elsewhere";
import { answerElsewhere, placeOfRun, steerElsewhere } from "./elsewhere/run_elsewhere";
import {
  applyQueuedTurnSettings,
  diffTurnSettings,
  readCurrentTurnSettings,
} from "./queued_prompt_settings";
import {
  changeWaiting,
  markComposerSteerShortcut,
  nativeSessionId,
  queueHere,
  registerSessionQueueActions,
  runPrompt,
  stopActiveRun,
} from "./run_prompt";
import { syncRegistryStatus } from "./session_events";
import { useSavedSession, type SavedIn } from "./use_saved_session";
import {
  keptByHost,
  makeSessionItemId,
  useWorkspaceStructuredSessionStore,
} from "./workspace_structured_session_store";

export interface UseWorkspaceStructuredSessionOptions {
  conversationId: string;
  workspaceId: string;
  title: string;
  folder?: string;
  spaceId?: string;
  scope?: string;
  viewerUserId: string;
  viewerName?: string;
  agentProfile: AgentProfile;
  agentLabel: string;
  engine?: string;
  registrySessionId?: string;
  /** The name the conversation was given, when it has one. */
  conversationName?: string;
  /** Where its earlier turns are. */
  savedIn?: SavedIn;
  /** Reads the page the person has open beside this chat, for the message they send now. */
  readPage?: () => Promise<OpenPage | undefined>;
}

function isSlashCommand(text: string): boolean {
  const trimmed = text.trimStart();
  return trimmed.startsWith("/") && !trimmed.startsWith("//");
}

export function useWorkspaceStructuredSession({
  conversationId,
  workspaceId,
  title,
  folder,
  spaceId,
  scope,
  viewerUserId,
  viewerName = "You",
  agentProfile,
  agentLabel,
  engine,
  registrySessionId,
  conversationName,
  savedIn = "here",
  readPage,
}: UseWorkspaceStructuredSessionOptions) {
  const session = useWorkspaceStructuredSessionStore((s) => s.sessions[conversationId]);
  const runs = useMemo(() => session?.runs ?? [], [session?.runs]);
  const activeRunId = session?.activeRunId ?? null;
  const error = session?.error ?? null;
  const personalQueue = useMemo(
    () => (session?.queue ?? []).filter((item) => item.ownerUserId === viewerUserId),
    [session?.queue, viewerUserId],
  );
  const activeSteerTokensRef = useRef<Map<string, { cancelled: boolean }>>(new Map());

  const agentEngine = engine || agentProfile.engine || "claude";
  // The computer running the active turn (or holding the remote folder) receives stop/steer/approvals.
  const elsewhere =
    Boolean(parseRemoteFolder(folder)) || Boolean(activeRunId && placeOfRun(activeRunId));
  const adapted = useMemo(
    () =>
      turnsConversation({
        conversationId,
        title,
        viewer: { id: viewerUserId, name: viewerName },
        agent: { id: agentProfile.id, name: agentLabel, engine: agentEngine },
        turns: runs,
      }),
    [
      agentEngine,
      agentLabel,
      agentProfile.id,
      conversationId,
      runs,
      title,
      viewerName,
      viewerUserId,
    ],
  );

  const saved = useSavedSession({
    account: viewerUserId,
    conversationId,
    workspaceId,
    folder,
    engine: agentEngine,
    agentLabel,
    name: conversationName,
    savedIn,
  });
  const { ready } = saved;

  // Keep useTurnItemsStore in sync so AgentConversationTranscript / AgentMessage renders
  // rich tool calls, reasoning, diffs, and inline EngineAsks approval cards.
  useEffect(() => {
    for (const { turn, result } of adapted.perTurn) {
      if (!result.turnItems.length) continue;
      if (turnIsOver(turn.status)) seedTurnItems(turn.run.id, result.turnItems);
      else baseTurnItems(turn.run.id, result.turnItems);
    }
  }, [adapted.perTurn]);

  // Clear pending steer cancel tokens when switching conversations or unmounting.
  useEffect(() => {
    const tokens = activeSteerTokensRef.current;
    return () => {
      for (const token of tokens.values()) token.cancelled = true;
      tokens.clear();
    };
  }, [conversationId]);

  const working = Boolean(activeRunId);

  // Capture Cmd/Ctrl+Enter in the composer textarea while a turn is running so pressing the
  // steer shortcut immediately steers the active turn instead of merely queueing.
  useEffect(() => {
    if (!working || typeof window === "undefined") return;
    const isMac = typeof navigator !== "undefined" && navigator.platform.includes("Mac");
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        event.key !== "Enter" ||
        event.shiftKey ||
        event.altKey ||
        event.repeat ||
        event.isComposing
      ) {
        return;
      }
      const mod = isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
      if (!mod) return;
      const target = event.target as HTMLElement | null;
      if (!target?.matches?.("[data-global-misty-launcher-input]")) return;
      markComposerSteerShortcut();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [working]);

  const sendPrompt = useCallback(
    async (
      text: string,
      files?: EngineRunFile[],
      override?: {
        folder?: string;
        engine?: string;
        title?: string;
        onRestoreDraft?: () => void;
      },
    ) => {
      // The agent is told what was said before, so the saved turns have to be here first.
      const [page] = await Promise.all([readPage?.(), ready()]);
      return runPrompt(
        {
          conversationId,
          workspaceId,
          title: override?.title ?? title,
          folder: override?.folder ?? folder,
          spaceId,
          scope,
          account: viewerUserId,
          agentId: agentProfile.id,
          engine: override?.engine || engine || agentProfile.engine || "",
          registrySessionId,
        },
        text,
        { files, page, onRestoreDraft: override?.onRestoreDraft },
      );
    },
    [
      agentProfile.engine,
      agentProfile.id,
      conversationId,
      engine,
      folder,
      readPage,
      ready,
      registrySessionId,
      scope,
      spaceId,
      title,
      viewerUserId,
      workspaceId,
    ],
  );

  const answerApproval = useCallback(
    async (runId: string, requestId: string, decision: ApprovalDecision) => {
      if (elsewhere)
        await answerElsewhere(runId, requestId, { kind: "approval", answer: decision });
      else await answerHere(runId, requestId, decision);
      useWorkspaceStructuredSessionStore.getState().appendEvent(
        conversationId,
        runId,
        "approval_decision",
        {
          approval_id: requestId,
          decision: decision.decision,
          actor_user_id: viewerUserId,
        },
        { status: "running" },
      );
      syncRegistryStatus(registrySessionId, "working", "");
    },
    [conversationId, elsewhere, registrySessionId, viewerUserId],
  );
  const questions = useMemo(
    () => (elsewhere ? questionsElsewhere(agentEngine) : undefined),
    [agentEngine, elsewhere],
  );

  /** Changes this computer's queue, and says so when that doesn't work. */
  const changeQueue = useCallback(
    async (change: (thread: string) => Promise<unknown>): Promise<boolean> => {
      try {
        const thread = await nativeSessionId({
          account: viewerUserId,
          workspaceId,
          conversationId,
        });
        await change(thread);
        return true;
      } catch (cause) {
        notify({ tone: "error", message: failureText(cause) });
        return false;
      }
    },
    [conversationId, viewerUserId, workspaceId],
  );
  /** Runs a waiting message next, and lets the ones behind it follow. */
  const runNext = useCallback(
    (itemId: string) =>
      changeQueue(async (thread) => {
        await threads.order(thread, [itemId]);
        await threads.hold(thread, false);
      }),
    [changeQueue],
  );
  const queuedItemOf = useCallback(
    (itemId: string | undefined) =>
      useWorkspaceStructuredSessionStore
        .getState()
        .sessions[conversationId]?.queue.find(
          (item) => item.id === itemId && item.ownerUserId === viewerUserId,
        ),
    [conversationId, viewerUserId],
  );

  const cancelSteer = useCallback(
    (itemId: string) => {
      const token = activeSteerTokensRef.current.get(itemId);
      if (token) token.cancelled = true;
      useWorkspaceStructuredSessionStore
        .getState()
        .setQueuedDeliveryState(conversationId, itemId, "queued", { statusNote: null });
    },
    [conversationId],
  );

  const steer = useCallback(
    async (text: string, queueItemId?: string): Promise<boolean> => {
      const store = useWorkspaceStructuredSessionStore.getState();
      const currentSession = store.sessions[conversationId];
      const currentActive = currentSession?.activeRunId;
      const trimmed = text.trim();
      if (!currentActive || !trimmed) return false;

      const queuedItem = queuedItemOf(queueItemId);
      const effectiveFiles = queuedItem?.files;

      // Warn if steering a prompt whose settings differ from the currently running turn.
      const candidateSettings =
        queuedItem?.settings ?? readCurrentTurnSettings(conversationId, agentEngine);
      const changes = diffTurnSettings(currentSession?.activeTurnSettings, candidateSettings);
      if (changes.length > 0) {
        store.setPendingSettingsWarning(conversationId, {
          id: makeSessionItemId("warn"),
          conversationId,
          prompt: trimmed,
          files: effectiveFiles,
          page: queuedItem?.page,
          queueItemId,
          intent: "steer",
          fromSettings: currentSession?.activeTurnSettings ?? {},
          toSettings: candidateSettings,
          changes,
          onKeepQueued: () => {
            const latest = useWorkspaceStructuredSessionStore.getState();
            latest.setPendingSettingsWarning(conversationId, null);
            if (queueItemId) {
              latest.setQueuedPromptSettings(
                conversationId,
                queueItemId,
                candidateSettings,
                viewerUserId,
              );
              latest.setQueuedDeliveryState(conversationId, queueItemId, "queued", {
                statusNote: null,
              });
            }
          },
          onEndTurnAndSend: async () => {
            const latest = useWorkspaceStructuredSessionStore.getState();
            latest.setPendingSettingsWarning(conversationId, null);
            if (queuedItem && keptByHost(queuedItem)) {
              if (await stopActiveRun({ conversationId, folder, registrySessionId }))
                await runNext(queuedItem.id);
              return;
            }
            const taken = queueItemId
              ? latest.takeQueuedPrompt(conversationId, queueItemId, viewerUserId)
              : undefined;
            const stopped = await stopActiveRun({
              conversationId,
              folder,
              registrySessionId,
            });
            if (!stopped) {
              if (taken) {
                useWorkspaceStructuredSessionStore
                  .getState()
                  .enqueuePrompt(
                    conversationId,
                    taken.text,
                    viewerUserId,
                    taken.files,
                    taken.page,
                    {
                      deliveryState: "queued",
                      settings: taken.settings,
                    },
                  );
              }
              return;
            }
            await applyQueuedTurnSettings(viewerUserId, conversationId, candidateSettings);
            await ready();
            const outcome = await runPrompt(
              {
                conversationId,
                workspaceId,
                title,
                folder,
                spaceId,
                scope,
                account: viewerUserId,
                agentId: agentProfile.id,
                engine: candidateSettings.engine || agentEngine,
                registrySessionId,
              },
              trimmed,
              {
                files: effectiveFiles,
                page: queuedItem?.page,
                settings: candidateSettings,
                bypassSettingsWarning: true,
              },
            );
            if (!outcome.ok && outcome.error) {
              notify({ tone: "error", message: outcome.error });
            }
          },
          onCancel: () => {
            const latest = useWorkspaceStructuredSessionStore.getState();
            latest.setPendingSettingsWarning(conversationId, null);
            if (queueItemId) {
              latest.setQueuedDeliveryState(conversationId, queueItemId, "queued");
            }
          },
        });
        return true;
      }

      const token = { cancelled: false };
      let itemId = queueItemId;
      const note = (deliveryState: "queued" | "after_turn", statusNote: string) => {
        if (itemId)
          useWorkspaceStructuredSessionStore
            .getState()
            .setQueuedDeliveryState(conversationId, itemId, deliveryState, { statusNote });
      };
      if (queueItemId) {
        activeSteerTokensRef.current.set(queueItemId, token);
        store.setQueuedDeliveryState(conversationId, queueItemId, "steering", { statusNote: null });
      }

      try {
        let ok = true;
        if (elsewhere) {
          if (effectiveFiles?.length) {
            const why = "Attachments on another computer wait for the next turn.";
            if (!token.cancelled) {
              note("after_turn", why);
              notify({ message: why });
            }
            return false;
          }
          // Trying the same message again never says it twice.
          const messageId = queueItemId ? `steer_${queueItemId}` : makeSessionItemId("steer");
          await steerElsewhere(currentActive, trimmed, messageId);
        } else {
          if (!queuedItem || !keptByHost(queuedItem)) {
            // It is saved in the queue first, so it runs next when the agent can't take it now.
            const queued = await queueHere(
              {
                conversationId,
                workspaceId,
                title,
                folder,
                spaceId,
                scope,
                account: viewerUserId,
                agentId: agentProfile.id,
                engine: agentEngine,
                registrySessionId,
              },
              trimmed,
              { files: effectiveFiles, page: queuedItem?.page, settings: candidateSettings },
            );
            if (!queued.id) throw new Error(queued.error || "This message couldn’t be sent.");
            if (queueItemId) store.cancelQueuedPrompt(conversationId, queueItemId, viewerUserId);
            itemId = queued.id;
          }
          if (token.cancelled || !itemId) return false;
          ok = await threads.steerWith(itemId, currentActive);
        }

        if (ok) {
          if (itemId) store.cancelQueuedPrompt(conversationId, itemId, viewerUserId);
          if (token.cancelled) notify({ message: "Already sent to the running turn." });
          return true;
        }
        // The turn ended meanwhile, and the message runs already.
        if (!queuedItemOf(itemId)) return true;
        if (!token.cancelled) {
          const reason = isSlashCommand(trimmed)
            ? "Slash commands run after the current turn."
            : "This agent couldn’t take a mid-turn steer right now; it will run next.";
          note("after_turn", reason);
          notify({ message: reason });
        }
        return false;
      } catch (cause) {
        const detail = failureText(cause);
        if (!token.cancelled) {
          note(elsewhere ? "after_turn" : "queued", detail);
          notify({ tone: "error", message: detail });
        }
        return false;
      } finally {
        if (queueItemId && activeSteerTokensRef.current.get(queueItemId) === token) {
          activeSteerTokensRef.current.delete(queueItemId);
        }
      }
    },
    [
      agentEngine,
      agentProfile.id,
      conversationId,
      elsewhere,
      folder,
      queuedItemOf,
      ready,
      registrySessionId,
      runNext,
      scope,
      spaceId,
      title,
      viewerUserId,
      workspaceId,
    ],
  );

  const sendQueuedItem = useCallback(
    async (itemId: string): Promise<boolean> => {
      const store = useWorkspaceStructuredSessionStore.getState();
      if (store.sessions[conversationId]?.activeRunId) return false;
      const waiting = queuedItemOf(itemId);
      if (waiting && keptByHost(waiting)) return runNext(itemId);
      store.setQueuedDeliveryState(conversationId, itemId, "sending", { statusNote: null });
      const item = store.takeQueuedPrompt(conversationId, itemId, viewerUserId);
      if (!item) return false;
      const [page] = await Promise.all([
        item.page ? Promise.resolve(item.page) : readPage?.(),
        ready(),
      ]);
      const nextEngine = item.settings?.engine || agentEngine;
      const outcome = await runPrompt(
        {
          conversationId,
          workspaceId,
          title,
          folder,
          spaceId,
          scope,
          account: viewerUserId,
          agentId: agentProfile.id,
          engine: nextEngine,
          registrySessionId,
        },
        item.text,
        {
          files: item.files,
          page,
          settings: item.settings,
          bypassSettingsWarning: true,
        },
      );
      if (!outcome.ok && outcome.error) {
        notify({ tone: "error", message: outcome.error });
      }
      return outcome.ok;
    },
    [
      agentEngine,
      agentProfile.id,
      conversationId,
      folder,
      queuedItemOf,
      readPage,
      ready,
      registrySessionId,
      runNext,
      scope,
      spaceId,
      title,
      viewerUserId,
      workspaceId,
    ],
  );

  useEffect(() => {
    return registerSessionQueueActions(conversationId, {
      steerItem: steer,
      cancelSteer,
      sendQueuedItem,
    });
  }, [cancelSteer, conversationId, sendQueuedItem, steer]);

  const stop = useCallback(async () => {
    await stopActiveRun({
      conversationId,
      folder,
      registrySessionId,
    });
  }, [conversationId, folder, registrySessionId]);

  const reorderQueue = useCallback(
    (itemId: string, targetIndex: number) => {
      useWorkspaceStructuredSessionStore
        .getState()
        .reorderQueue(conversationId, itemId, targetIndex, viewerUserId);
      const now = useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.queue;
      const ids = now?.filter(keptByHost).map(({ id }) => id);
      if (ids?.includes(itemId)) void changeQueue((thread) => threads.order(thread, ids));
    },
    [changeQueue, conversationId, viewerUserId],
  );

  const editQueuedPrompt = useCallback(
    (itemId: string, nextText: string) => {
      const item = queuedItemOf(itemId);
      const text = nextText.trim();
      if (text && item && keptByHost(item))
        void changeQueue(() => changeWaiting({ spaceId, folder }, itemId, text));
      useWorkspaceStructuredSessionStore
        .getState()
        .editQueuedPrompt(conversationId, itemId, nextText, viewerUserId);
    },
    [changeQueue, conversationId, folder, queuedItemOf, spaceId, viewerUserId],
  );

  const cancelQueuedPrompt = useCallback(
    (itemId: string) => {
      const token = activeSteerTokensRef.current.get(itemId);
      if (token) token.cancelled = true;
      const item = queuedItemOf(itemId);
      if (item && keptByHost(item)) void changeQueue(() => threads.remove(itemId));
      useWorkspaceStructuredSessionStore
        .getState()
        .cancelQueuedPrompt(conversationId, itemId, viewerUserId);
    },
    [changeQueue, conversationId, queuedItemOf, viewerUserId],
  );

  return {
    conversation: adapted.conversation,
    approvals: adapted.approvals,
    pendingApprovals: adapted.pendingApprovals,
    runs,
    activeRunId,
    working,
    error,
    queue: personalQueue,
    hasOlder: session?.hasOlder ?? false,
    loadOlder: saved.loadOlder,
    loading: saved.loading,
    problem: saved.problem,
    reload: saved.reload,
    sendPrompt,
    answerApproval,
    questions,
    steer,
    cancelSteer,
    sendQueuedItem,
    stop,
    reorderQueue,
    editQueuedPrompt,
    cancelQueuedPrompt,
  };
}
