import { invoke } from "@/native/invoke";
import { supersedeRunQuestions } from "@/features/agents/local_run";
import {
  conversationMessage,
  updateConversation,
  type MistyGet,
  type MistySet,
} from "@/features/agents/conversations/state/misty_store_updates";

let steeringRequest:
  { accountId: string; invocationId: string; text: string; pending?: Promise<void> } | undefined;

export function resetSteering() {
  steeringRequest = undefined;
}

function runningReplyRun(state: ReturnType<MistyGet>, conversationId: string | undefined) {
  const replies = state.conversations
    .find((conversation) => conversation.id === conversationId)
    ?.messages.filter((message) => message.role === "assistant");
  const latest = replies?.[replies.length - 1];
  return latest && (latest.state === "pending" || latest.state === "streaming")
    ? latest.invocationId
    : undefined;
}

export async function steerResponse(
  set: MistySet,
  get: MistyGet,
  text: string,
  conversationId = get().activeConversationId,
) {
  const state = get();
  const foreground =
    state.working &&
    conversationId === (state.invocationConversationId ?? state.activeConversationId)
      ? state.invocationId
      : undefined;
  const runId = foreground ?? runningReplyRun(state, conversationId);
  if (!text.trim() || !runId)
    throw new Error("Open the active task conversation before sending a follow-up.");
  if (
    !steeringRequest ||
    steeringRequest.accountId !== state.accountId ||
    steeringRequest.invocationId !== runId ||
    steeringRequest.text !== text
  )
    steeringRequest = {
      accountId: state.accountId,
      invocationId: runId,
      text,
    };
  const request = steeringRequest;
  if (request.pending) return request.pending;
  request.pending = (async () => {
    const sequence = await invoke<string | null>("agent_run_steer", {
      runId: request.invocationId,
      text,
    });
    if (!sequence) throw new Error("This task has finished. Send this as a new message.");
    const receipt = { sequence };
    void supersedeRunQuestions(request.accountId, conversationId!, request.invocationId).catch(
      () => undefined,
    );
    if (get().accountId !== request.accountId) return;
    const id = `${request.invocationId}-steering-${receipt.sequence}`;
    updateConversation(set, get, conversationId, (conversation) => ({
      ...conversation,
      messages: conversation.messages.some((m) => m.id === id)
        ? conversation.messages
        : [
            ...conversation.messages,
            {
              ...conversationMessage("user", "ask", text),
              id,
              state: "completed",
              activity: "Queued for the next safe boundary",
            },
          ],
    }));
    if (get().query === text) set({ query: "", error: null });
    if (steeringRequest === request) steeringRequest = undefined;
  })().finally(() => {
    request.pending = undefined;
  });
  return request.pending;
}
