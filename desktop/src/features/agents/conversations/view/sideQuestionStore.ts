import { create } from "zustand";
import { saidInTurns } from "@misty/agent-kit/conversation/turnsConversation";
import type { GlobalAiMessage } from "@misty/agent-kit/conversation/conversationTypes";
import { turnIsOver, type ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { mistyEngine } from "@misty/agent-kit/engines/engineModels";
import { parseRemoteFolder, type RemoteFolder } from "@misty/core/project/remoteFolder";
import { defaultEngineId, followEngineRun } from "@features/agents/engines/engineRun";
import { agentAccountId } from "@features/agents/personal/agentAccount";
import { aiSurfaceAPI } from "@features/agents/runs/invocations/api";
import { conversationIdFor } from "@features/agents/runs/local-run/runIdentity";
import { threadForkPrepare } from "@api/native/threadFork";
import { hasTauriInternals } from "@shared/platform/tauri";
import { sliceTurnsUpToMessage } from "./forkTurns";

export interface SideQuestionCommand {
  command: "btw" | "side";
  question: string;
}

/**
 * Detects `/btw ...` or `/side ...` at the start of a composer draft.
 * Returns `null` for ordinary messages and other slash commands.
 */
export function parseSideQuestionCommand(input: string): SideQuestionCommand | null {
  const trimmed = input.trim();
  const match = /^\/(btw|side)(?:\s+([\s\S]*))?$/i.exec(trimmed);
  if (!match) return null;
  return {
    command: match[1]!.toLowerCase() as "btw" | "side",
    question: (match[2] ?? "").trim(),
  };
}

export interface SideHistoryTurn {
  prompt: string;
  reply?: string;
  at: string;
}

/** The finished helper a side chat starts from, in place of the chat it hangs beside. */
export interface SideHelper {
  id: string;
  title: string;
  history: SideHistoryTurn[];
}

export interface SideExchange {
  id: string;
  question: string;
  answer: string;
  status: "running" | "completed" | "failed" | "canceled";
  error?: string;
}

export interface SideSessionState {
  sideConversationId: string;
  mode: "pending" | "forked" | "ephemeral";
  anchorMessage: GlobalAiMessage | null;
  helper: SideHelper | null;
  pendingQuestion: string | null;
  exchanges: SideExchange[];
}

export interface RemoteSideQuestionRequest {
  folder: RemoteFolder;
  sideConversationId: string;
  exchangeId: string;
  account: string;
  engine: string;
  prompt: string;
  history: SideHistoryTurn[];
  onText(text: string): void;
  signal: AbortSignal;
}

interface SideQuestionStore {
  byConversation: Record<string, SideSessionState>;
  /** How many panels show each conversation's side chat. */
  panels: Record<string, number>;
  /** Says that a panel can show this conversation's side chat, until what it returns is called. */
  addPanel(conversationId: string): () => void;
  open(conversationId: string, question?: string, anchorMessage?: GlobalAiMessage | null): void;
  openHelper(conversationId: string, helper: SideHelper): void;
  consumePending(conversationId: string): string | null;
  setMode(conversationId: string, mode: SideSessionState["mode"]): void;
  addExchange(conversationId: string, exchange: SideExchange): void;
  updateExchange(conversationId: string, exchangeId: string, patch: Partial<SideExchange>): void;
  close(conversationId: string): void;
}

const stamp = () => `${Date.now().toString(36)}-${crypto.randomUUID().slice(0, 4)}`;

const newSession = (conversationId: string): SideSessionState => ({
  sideConversationId: `side-${conversationId.replace(/[^A-Za-z0-9_-]/g, "").slice(-16) || "chat"}-${stamp()}`,
  mode: "pending",
  anchorMessage: null,
  helper: null,
  pendingQuestion: null,
  exchanges: [],
});

export const useSideQuestionStore = create<SideQuestionStore>((set, get) => {
  const put = (conversationId: string, session: SideSessionState) =>
    set((state) => ({ byConversation: { ...state.byConversation, [conversationId]: session } }));
  const change = (
    conversationId: string,
    patch: (session: SideSessionState) => Partial<SideSessionState>,
  ) => {
    const session = get().byConversation[conversationId];
    if (session) put(conversationId, { ...session, ...patch(session) });
  };
  return {
    byConversation: {},
    panels: {},

    addPanel(conversationId) {
      const count = (by: number) =>
        set(({ panels }) => ({
          panels: { ...panels, [conversationId]: (panels[conversationId] ?? 0) + by },
        }));
      count(1);
      return () => count(-1);
    },

    open(conversationId, question, anchorMessage = null) {
      const pendingQuestion = question?.trim() || null;
      const existing = get().byConversation[conversationId];
      if (existing && (!anchorMessage || existing.anchorMessage === anchorMessage))
        change(conversationId, (session) => ({
          pendingQuestion: pendingQuestion ?? session.pendingQuestion,
        }));
      else put(conversationId, { ...newSession(conversationId), anchorMessage, pendingQuestion });
    },

    openHelper(conversationId, helper) {
      if (get().byConversation[conversationId]?.helper?.id === helper.id) return;
      put(conversationId, { ...newSession(conversationId), mode: "ephemeral", helper });
    },

    consumePending(conversationId) {
      const question = get().byConversation[conversationId]?.pendingQuestion;
      if (!question) return null;
      change(conversationId, () => ({ pendingQuestion: null }));
      return question;
    },

    setMode: (conversationId, mode) => change(conversationId, () => ({ mode })),

    addExchange: (conversationId, exchange) =>
      change(conversationId, ({ exchanges }) => ({ exchanges: [...exchanges, exchange] })),

    updateExchange: (conversationId, exchangeId, patch) =>
      change(conversationId, ({ exchanges }) => ({
        exchanges: exchanges.map((item) => (item.id === exchangeId ? { ...item, ...patch } : item)),
      })),

    close(conversationId) {
      const { [conversationId]: closed, ...others } = get().byConversation;
      if (closed) set({ byConversation: others });
    },
  };
});

/** Opens the side-question panel for `conversationId` without interrupting any active turn. */
export function openSideQuestion(
  conversationId: string,
  question?: string,
  anchorMessage?: GlobalAiMessage | null,
): void {
  useSideQuestionStore.getState().open(conversationId, question, anchorMessage);
}

/** Whether a side chat has somewhere to open for `conversationId`. */
export const useHasSideChat = (conversationId: string | undefined): boolean =>
  useSideQuestionStore((state) => Boolean(conversationId && state.panels[conversationId]));

/** Dismisses the side-question panel for `conversationId`. */
export function closeSideQuestion(conversationId: string): void {
  useSideQuestionStore.getState().close(conversationId);
}

function errorMessage(cause: unknown): string {
  if (cause instanceof Error && cause.message) return cause.message;
  if (typeof cause === "string" && cause.trim()) return cause.trim();
  return "Couldn’t answer the side question.";
}

function buildSeedHistory(
  runs: readonly ConversationTurn[],
  anchorMessage: GlobalAiMessage | null,
): { atRunId: string | null; history: SideHistoryTurn[] } {
  const sourceTurns = anchorMessage
    ? sliceTurnsUpToMessage(runs, anchorMessage).sourceTurns
    : runs.filter((turn) => turnIsOver(turn.status));
  return { atRunId: sourceTurns.at(-1)?.run.id ?? null, history: saidInTurns(sourceTurns) };
}

async function resolveNativeId(
  account: string,
  workspaceId: string,
  conversationId: string,
): Promise<string> {
  return /^[A-Za-z0-9_-]{1,128}$/.test(conversationId)
    ? conversationId
    : conversationIdFor(account, JSON.stringify(["workspace", workspaceId, conversationId]));
}

function frameSidePrompt(question: string, isFirst: boolean, helper: SideHelper | null): string {
  if (!isFirst) return question;
  return [
    helper
      ? "Answer this quick side question about the finished helper's work above concisely."
      : "Answer this quick side question about our conversation concisely.",
    "Do not edit files or run destructive commands; only inspect and answer directly.",
    "",
    question,
  ].join("\n");
}

export interface ExecuteSideQuestionParams {
  conversationId: string;
  workspaceId: string;
  account: string;
  folder?: string;
  spaceId?: string;
  engine?: string;
  agentId: string;
  runs: readonly ConversationTurn[];
  mainWorking: boolean;
  question: string;
  signal: AbortSignal;
  runRemote?: (request: RemoteSideQuestionRequest) => Promise<{ text: string; error?: string }>;
}

/**
 * Executes one side-question exchange against a dedicated `side-*` conversation ID so the main
 * running agent is never interrupted, queued onto, or mutated.
 */
export async function executeSideQuestion(params: ExecuteSideQuestionParams): Promise<void> {
  const {
    conversationId,
    workspaceId,
    account,
    folder,
    spaceId,
    engine,
    agentId,
    runs,
    mainWorking,
    question,
    signal,
    runRemote,
  } = params;

  const activeSession = useSideQuestionStore.getState().byConversation[conversationId];
  if (!activeSession) return;

  const exchangeId = `sq_${stamp()}`;
  const priorExchanges = activeSession.exchanges.filter(
    (item) => item.status === "completed" || item.status === "canceled",
  );
  const isFirst = activeSession.exchanges.length === 0;
  useSideQuestionStore.getState().addExchange(conversationId, {
    id: exchangeId,
    question,
    answer: "",
    status: "running",
  });

  const update = (patch: Partial<SideExchange>) =>
    useSideQuestionStore.getState().updateExchange(conversationId, exchangeId, patch);
  const finish = ({ text, error }: { text?: string; error?: string }) =>
    update(
      !error
        ? { answer: text, status: "completed", error: undefined }
        : error === "Stopped."
          ? { answer: text || undefined, status: "canceled", error: undefined }
          : { answer: text || undefined, status: "failed", error },
    );

  try {
    const effectiveEngine = engine && engine !== mistyEngine ? engine : await defaultEngineId();
    const remote = parseRemoteFolder(folder);
    const { helper } = activeSession;
    const { atRunId, history: baseHistory } = helper
      ? { atRunId: null, history: helper.history }
      : buildSeedHistory(runs, activeSession.anchorMessage);
    const priorSideHistory: SideHistoryTurn[] = priorExchanges.map((item) => ({
      prompt: item.question,
      reply: item.answer || undefined,
      at: new Date().toISOString(),
    }));

    let mode = activeSession.mode;
    if (mode === "pending") {
      const canTryNativeFork =
        !mainWorking &&
        !remote &&
        Boolean(folder) &&
        hasTauriInternals() &&
        (effectiveEngine === "claude" || effectiveEngine === "codex");
      if (canTryNativeFork) {
        try {
          const nativeMainId = await resolveNativeId(account, workspaceId, conversationId);
          const prepared = await threadForkPrepare({
            sourceConversationId: nativeMainId,
            targetConversationId: activeSession.sideConversationId,
            sourceEngine: effectiveEngine,
            targetEngine: effectiveEngine,
            sourceFolder: folder!,
            targetFolder: folder!,
            atRunId,
          });
          mode =
            prepared.mode === "native_immediate" || prepared.mode === "native_on_next_turn"
              ? "forked"
              : "ephemeral";
        } catch {
          mode = "ephemeral";
        }
      } else {
        mode = "ephemeral";
      }
      useSideQuestionStore.getState().setMode(conversationId, mode);
    }

    if (signal.aborted) return;

    const fullHistory = mode === "forked" ? undefined : [...baseHistory, ...priorSideHistory];
    const framedPrompt = frameSidePrompt(question, isFirst, helper);

    if (remote) {
      if (!runRemote) {
        update({
          status: "failed",
          error: "Side questions on another computer aren’t connected on this view.",
        });
        return;
      }
      const result = await runRemote({
        folder: remote,
        sideConversationId: activeSession.sideConversationId,
        exchangeId,
        account,
        engine: effectiveEngine,
        prompt: framedPrompt,
        history: [...baseHistory, ...priorSideHistory],
        onText: (text) => update({ answer: text }),
        signal,
      });
      finish(result);
      return;
    }

    const isGemini = effectiveEngine === "gemini";
    const created = await aiSurfaceAPI.createInvocation({
      trigger: "message",
      prompt: framedPrompt,
      engineId: effectiveEngine,
      agentId,
      spaceId: spaceId || undefined,
      conversationId: activeSession.sideConversationId,
      workspaceFolder: folder || undefined,
      collaborationMode: isGemini ? "act" : "plan",
      permissionMode: isGemini ? "supervised" : "plan",
      historyTurns: fullHistory?.length
        ? fullHistory.map((turn) => ({
            prompt: turn.prompt,
            reply: turn.reply,
            created_at: turn.at,
          }))
        : undefined,
      idempotencyKey: `misty:side:${activeSession.sideConversationId}:${exchangeId}:${agentAccountId()}`,
    });

    const result = await followEngineRun(created.invocationId, {
      onText: (text) => update({ answer: text }),
      signal,
    });
    finish(result);
  } catch (cause) {
    if (signal.aborted) {
      update({ status: "canceled" });
    } else {
      update({ status: "failed", error: errorMessage(cause) });
    }
  }
}
