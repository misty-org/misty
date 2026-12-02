import { runtimeAiAPI as aiSurfaceAPI } from "@/features/agents/agents_runtime";
import {
  finishLocalExecution,
  pauseLocalExecution,
} from "@/features/agents/runs/local-execution/local_execution_state";
import { createMistyPanelState } from "./misty_panel_state";
import type { MistyState } from "./misty_state";
import { replaceActiveGlobalInvocationStream } from "./misty_store_updates";
import { create } from "zustand";
import { clearUncertainAdmissions } from "@/features/agents/conversations/ask/start_invocation";
import { createSubmitAnswer } from "@/features/agents/conversations/ask/submit_answer";
import { settleRun } from "@/features/agents/conversations/ask/settle_run";
import { flushStreamedText } from "@/features/agents/conversations/ask/misty_invocation_events";
import { startRunReconciler } from "@/features/agents/conversations/ask/run_reconciler";
import { resetMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import { createMistyConversationActions } from "@/features/agents/conversations/ask/misty_conversation_actions";
import { persistLocalChats } from "./local_chat_sync";
import { advanceSubmissionEpoch } from "@/features/agents/conversations/ask/misty_submission_epoch";
import { placeUnplacedChats } from "./conversation_space";
import { onSpaceWindowSwitch, personalSpaceId, useSpaceWindowStore } from "@/features/app-windows";
import { resetSteering, steerResponse } from "@/features/agents/conversations/ask/misty_steering";
import { notify } from "@misty/ui";

export const useMistyStore = create<MistyState>((set, get) => ({
  ...createMistyPanelState(set, get),
  executionMode: "user",
  setAccount: (accountId) => {
    if (get().accountId === accountId) return;
    resetMistyDraftAttachments(accountId);
    advanceSubmissionEpoch();
    resetSteering();
    clearUncertainAdmissions();
    void finishLocalExecution();
    replaceActiveGlobalInvocationStream();
    createMistyPanelState(set, get).setAccount(accountId);
    set({
      selectedAgentId: undefined,
      executionMode: "user",
      selectedSpaceId: "",
      targets: [],
      handoff: undefined,
      thinkingMode: "normal",
      thinkingModeExplicit: false,
      invocationId: undefined,
      invocationConversationId: undefined,
      pendingArtifact: undefined,
      artifactPaneId: undefined,
      artifactConversationId: undefined,
      screenLabel: undefined,
    });
  },
  removeContext: (id) =>
    set({
      context: get().context.filter((ref) => ref.id !== id),
      handoff: undefined,
    }),
  ...createMistyConversationActions(set, get),
  cancelResponse: async () => {
    advanceSubmissionEpoch();
    const accountId = get().accountId;
    const invocationId = get().invocationId;
    flushStreamedText();
    settleRun(set, get, { state: "canceled" });
    let stopped = true;
    await pauseLocalExecution().catch(() => {
      stopped = false;
    });
    if (invocationId && get().accountId === accountId)
      await aiSurfaceAPI.cancelInvocation(invocationId).catch(() => {
        stopped = false;
      });
    if (!stopped)
      notify({
        message: "Couldn't stop the reply. It may still be running.",
        tone: "error",
        action: {
          label: "Try again",
          onSelect: () => {
            if (invocationId) void aiSurfaceAPI.cancelInvocation(invocationId).catch(() => {});
          },
        },
      });
  },
  steerResponse: (text, conversationId) => steerResponse(set, get, text, conversationId),
  submit: async () => get().submitAnswer(get().query),
  submitAnswer: createSubmitAnswer(set, get),
}));

persistLocalChats((listener) => useMistyStore.subscribe(listener));

function placeOldChats() {
  const personalId = personalSpaceId();
  const { accountId, conversations } = useMistyStore.getState();
  if (!personalId || useSpaceWindowStore.getState().personalSpaceOwner !== accountId) return;
  const placed = placeUnplacedChats(conversations, personalId);
  if (placed !== conversations) useMistyStore.setState({ conversations: placed });
}
useSpaceWindowStore.subscribe((state, previous) => {
  if (state.personalSpaceOwner !== previous.personalSpaceOwner) placeOldChats();
});
useMistyStore.subscribe((state, previous) => {
  if (state.conversations !== previous.conversations) placeOldChats();
});

onSpaceWindowSwitch(() => useMistyStore.setState({ draftSpaceId: undefined }));

startRunReconciler(useMistyStore);
