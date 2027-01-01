import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window";
import { create } from "zustand";
import { apiRequest } from "@api/client/request";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import { botQuestionOf } from "@misty/agent-kit/bots/botWire";
import { listWaiting } from "@misty/agent-kit/bots/waiting";
import { rememberSiteGrant } from "@features/agents/grants/localSiteGrants";
import { hasTauriInternals } from "@shared/platform/tauri";
import { startTellingNativeTheAccount } from "@features/agents/personal/agentAccount";
import { useOpenQuestions } from "./openQuestions";

export interface ActionQuestion {
  id: string;
  kind: "payment" | "send" | "delete" | "publish" | "account" | "action";
  control: string;
  reason: string;
  site: string;
  origin?: string;
  rememberable?: boolean;
  agentId: string;
  taskId: string;
  conversationId?: string;
  /** Set when the server keeps the question: any of the owner's devices may answer it, with a signature. */
  question?: BotApprovalQuestion | null;
}

export const useActionQuestions = create<{
  items: ActionQuestion[];
  /** The chat on screen, which shows its own questions. */
  openChat: string;
  /** The Bot's conversation on screen, which does the same. */
  openBotChat: string;
}>(() => ({ items: [], openChat: "", openBotChat: "" }));

const without = (id: string) =>
  useActionQuestions.setState((state) => ({ items: state.items.filter((item) => item.id !== id) }));

/** Takes a question away that was answered. */
export const closeActionQuestion = without;

/** The questions the panel over the window shows. One the server keeps goes when its time is up. */
export const useFloatingQuestions = () => {
  const { items, openChat, openBotChat } = useActionQuestions();
  const open = useOpenQuestions(items.flatMap((item) => (item.question ? [item.question] : [])));
  return items.filter((item) => {
    if (!item.question) return true;
    if (!open.includes(item.question)) return false;
    const onScreen = item.question.bot_id ? openBotChat : openChat;
    return !onScreen || ![item.conversationId, item.question.session_id].includes(onScreen);
  });
};

/** What closed while the background program was away was never told, so the server says what is still open. */
async function dropClosedQuestions() {
  if (!useActionQuestions.getState().items.some((item) => item.question)) return;
  const waiting = await listWaiting(apiRequest);
  const open = new Set(waiting.map((item) => item.question?.id));
  useActionQuestions.setState((state) => ({
    items: state.items.filter((item) => !item.question || open.has(item.id)),
  }));
}

let listening = false;
export function listenForActionQuestions() {
  if (listening || !hasTauriInternals()) return;
  listening = true;
  startTellingNativeTheAccount();
  const window = getCurrentWindow();
  void window.listen<ActionQuestion>("misty://agent-action-confirm", ({ payload }) => {
    const question = payload.question
      ? botQuestionOf({ ...payload.question, state: payload.question.state ?? "pending" })
      : null;
    useActionQuestions.setState((state) => ({
      items: [...state.items.filter((item) => item.id !== payload.id), { ...payload, question }],
    }));
    void window.requestUserAttention(UserAttentionType.Critical).catch(() => {});
  });
  void window.listen<{ id: string }>("misty://agent-action-confirm-closed", ({ payload }) =>
    without(payload.id),
  );
  void window.listen(
    "misty://host-connected",
    () => void dropClosedQuestions().catch(() => undefined),
  );
}

export async function answerActionQuestion(id: string, allow: boolean, remember = false) {
  const question = useActionQuestions.getState().items.find((item) => item.id === id);
  try {
    if (allow && remember && question?.rememberable && question.origin)
      await rememberSiteGrant({
        agentId: question.agentId,
        kind: question.kind,
        origin: question.origin,
      });
    await invoke("agent_action_confirm", { id, allow });
  } finally {
    without(id);
  }
}

export function actionQuestionVerb(question: Pick<ActionQuestion, "kind">) {
  return {
    payment: "pay or buy",
    send: "send messages",
    delete: "delete things",
    publish: "post or publish",
    account: "use your account",
    action: "take this step",
  }[question.kind];
}

export function actionQuestionRemembers(question: Pick<ActionQuestion, "kind" | "origin">) {
  if (question.kind === "account") return `Always allow using your account on ${question.origin}`;
  return `Always allow ${actionQuestionVerb(question)} on ${question.origin} while the chat is in Auto`;
}

export function actionQuestionHasDetails(question: Pick<ActionQuestion, "control">) {
  return question.control.includes("\n") || question.control.length > 120;
}

export function actionQuestionText(question: ActionQuestion, agentName: string) {
  const verb = {
    payment: "pay or buy",
    send: "send a message",
    delete: "delete something",
    publish: "post or publish",
    account: "use your account",
    action: "take this step",
  }[question.kind];
  const where = question.site ? ` on ${question.site}` : "";
  if (!question.control) return `${agentName} wants to ${verb}${where}.`;
  if (actionQuestionHasDetails(question)) return `${agentName} wants to ${verb}${where}:`;
  return `${agentName} wants to ${verb}${where}: ${question.control}.`;
}
