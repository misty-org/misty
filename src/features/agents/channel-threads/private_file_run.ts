// T3 Code apps/web/src/components/chat/useComposerSend.ts (3230a8a3, MIT)
// binds a turn to its prepared attachments. Misty resolves those IDs inside
// the desktop host, never through the channel message or shared upload API.
import { readAPISessionGeneration, isAPISessionTransitioning } from "@/api/client/session";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";
import { runtimeAiAPI, subscribeAgentsInvocation } from "@/features/agents/agents_runtime";
import { verifyLocalAgentTarget } from "@/features/agents/conversations/ask/local_agent_draft";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import {
  readThreadDraft,
  threadDraftKey,
  type PromptStashEntry,
} from "@/features/agents/conversations/composer/prompt_stash";
import { maxMistyDraftAttachments } from "@/features/agents/conversations/composer/misty_image_values";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { composeReply } from "@/features/agents/conversations/view/reply_quote";
import type {
  GlobalAiMessage,
  MistyImageAttachment,
} from "@/features/agents/conversations/state/conversation_types";
import { defaultEngineId } from "@/features/agents/engines/engine_run";
import { listEngines, mistyEngine } from "@/features/agents/engines/engines_api";
import { applyOutput, emptyTurnItems, type TurnItems } from "@/features/agents/turns/turn_items";
import { useChannelDevicesStore } from "./channel_hosting";
import { localDeviceRequired, selectedOtherDevice, supportsFileReview } from "./attachment_access";
import { threadPromptLengthError } from "./thread_body";
import { blankTurnMessage, endingEvents, reduceTurnMessage } from "./turn_reducer";
import type { ThreadPlace } from "./thread_types";

export interface FileReviewDraft {
  place: ThreadPlace;
  accountId: string;
  draft: string;
  files: MistyImageAttachment[];
  reply: PromptStashEntry["reply"];
  planning: boolean;
}
export interface FileReviewState {
  phase: "preparing" | "running" | "failed" | "stopped" | "completed";
  runId?: string;
  message: GlobalAiMessage;
  items: TurnItems;
  error?: string;
}

export function filePrompt(input: FileReviewDraft) {
  return composeReply(input.reply, input.draft.trim() ? input.draft : "Review the attached files.");
}

function privateAgentForDraft(input: FileReviewDraft) {
  const { place, accountId } = input;
  const roster = usePersonalAgentsStore.getState();
  const agent = roster.agents.find(
    (item) => item.id === place.agentId && item.space_id === place.spaceId,
  );
  if (roster.accountId !== accountId || !agent?.enabled || agent.owner_user_id !== accountId)
    throw new Error("The private agent changed. Reopen the review.");
  return agent;
}

export function capturePrivateDraft(input: FileReviewDraft) {
  const { place, accountId, files } = input;
  const scope = threadDraftKey(accountId, place);
  const generation = useMistyDraftAttachments.getState().generation;
  const session = readAPISessionGeneration();
  const windowKey = currentWindowId();
  const profileId = currentProfile().id;
  const prompt = filePrompt(input);
  function verifyOwner() {
    const drafts = useMistyDraftAttachments.getState();
    const active = useMistyStore.getState();
    const target = spaceWindow();
    if (
      !accountId ||
      accountId !== agentAccountId() ||
      active.accountId !== accountId ||
      drafts.accountId !== accountId ||
      generation !== drafts.generation ||
      isAPISessionTransitioning() ||
      readAPISessionGeneration() !== session ||
      !place.spaceId ||
      currentWindowId() !== windowKey ||
      currentProfile().id !== profileId ||
      target.spaceId !== place.spaceId
    )
      throw new Error("Return to the original account and Space for this private run.");
    privateAgentForDraft(input);
    if (selectedOtherDevice(useChannelDevicesStore.getState(), place.channelId))
      throw new Error(localDeviceRequired);
  }
  function verify() {
    verifyOwner();
    const active = useMistyStore.getState();
    const drafts = useMistyDraftAttachments.getState();
    const current = drafts.drafts[place.threadId];
    if (
      (current?.length ?? 0) !== files.length ||
      files.some((f, i) => current?.[i] !== f || f.state !== "ready") ||
      readThreadDraft(active, scope) !== input.draft ||
      drafts.replies[scope] !== input.reply
    )
      throw new Error("Your draft changed. Review the updated files and message first.");
  }
  return { input, prompt, verify, verifyOwner };
}
export function captureFileReview(input: FileReviewDraft) {
  const { prompt, verify } = capturePrivateDraft(input);
  return { input, prompt, verify };
}
export type FileReview = ReturnType<typeof captureFileReview>;

export async function providerForFileReview(review: FileReview) {
  review.verify();
  const agent = privateAgentForDraft(review.input);
  const engineId =
    agent.engine && agent.engine !== mistyEngine ? agent.engine : await defaultEngineId();
  review.verify();
  if (!supportsFileReview(engineId))
    throw new Error(
      "Private file runs currently support Claude Code and Codex. Choose one of those agents.",
    );
  // Refresh the native descriptor rather than trusting a cached version.
  // A running desktop host may predate hot-reloaded UI code and ignore unknown flags.
  const engine = (await listEngines()).find((item) => item.id === engineId);
  review.verify();
  if (engine?.supportsPrivateAttachments !== true)
    throw new Error(
      "Private file reviews require an updated Misty desktop app. Your draft is unchanged.",
    );
  if (
    !engine.installed ||
    (review.input.files.some((f) => f.mimeType.startsWith("image/")) && !engine.supportsImages)
  )
    throw new Error(
      "This CLI cannot open the selected files on this Mac. Check its installation and image support.",
    );
  return engineId;
}

export function runPrivateFiles(
  review: FileReview,
  expectedProvider: string,
  update: (state: FileReviewState) => void,
) {
  const {
    input: { accountId, place, files, planning },
    prompt,
  } = review;
  const nonce = crypto.randomUUID();
  return runPrivateTurn(review.verify, update, async (verify) => {
    if (!hasTauriInternals() || isMobileApp())
      throw new Error("Open Misty on your Mac for a private file run.");
    if (
      !files.length ||
      files.length > maxMistyDraftAttachments ||
      files.some((file) => !file.id.startsWith("attachment_"))
    )
      throw new Error("Reattach the files from this Mac before starting.");
    if (prompt.trimStart().startsWith("/"))
      throw new Error("Use a message instead of a slash command with attachments.");
    const lengthError = threadPromptLengthError(prompt);
    if (lengthError) throw new Error(lengthError);
    const { ctx, agent } = await verifyLocalAgentTarget(place);
    verify();
    const engineId = await providerForFileReview(review);
    verify();
    if (engineId !== expectedProvider)
      throw new Error("The CLI changed. Reopen the review before sharing these files.");
    const checkLaunch = () => {
      verify();
      ctx.guard();
      const roster = usePersonalAgentsStore.getState();
      if (
        roster.accountId !== accountId ||
        !roster.agents.includes(agent) ||
        !agent.enabled ||
        agent.id !== place.agentId ||
        agent.owner_user_id !== accountId ||
        agent.space_id !== place.spaceId
      )
        throw new Error("The private agent changed. Reopen the review.");
    };
    checkLaunch();
    return {
      agentId: agent.id,
      agentDefinition: agent,
      engineId,
      mode: "drawer",
      surfaceId: "global",
      trigger: "message",
      executionMode: "user",
      prompt,
      context: [],
      attachmentIds: files.map((f) => f.id),
      attachmentNames: Object.fromEntries(files.map((f) => [f.id, f.name])),
      permissionMode: planning ? "plan" : "supervised",
      collaborationMode: planning ? "plan" : "act",
      privateAttachmentRun: { accountId, verify: checkLaunch },
      idempotencyKey: "private-file-review:" + nonce,
    };
  });
}

export function runPrivateTurn(
  check: () => void,
  update: (state: FileReviewState) => void,
  prepare: (verify: () => void) => Promise<AiInvocationRequest>,
) {
  const nonce = crypto.randomUUID();
  let state: FileReviewState = {
    phase: "preparing",
    message: blankTurnMessage(nonce, new Date().toISOString()),
    items: emptyTurnItems(),
  };
  let stopRequested = false;
  let finished = false;
  let unsubscribe: (() => void) | undefined;
  const emit = (patch: Partial<FileReviewState>) => {
    state = { ...state, ...patch };
    update(state);
  };
  const finish = (phase: FileReviewState["phase"], error?: string) => {
    if (finished) return;
    finished = true;
    unsubscribe?.();
    emit({ phase, error });
  };
  const verify = () => {
    if (stopRequested || finished) throw new Error("Local run stopped.");
    check();
  };
  let launching: ReturnType<typeof runtimeAiAPI.createInvocation> | undefined;
  const stop = async (failure?: string) => {
    if (finished || stopRequested) return;
    stopRequested = true;
    try {
      // The native start command may already be in flight. Wait for its ID
      // before marking the review stopped, even after changing panes.
      const runId = state.runId ?? (await launching?.catch(() => undefined))?.invocationId;
      if (runId) await runtimeAiAPI.cancelInvocation(runId);
      finish(failure ? "failed" : "stopped", failure);
    } catch {
      stopRequested = false;
      if (!finished) emit({ error: "Could not stop the local run. Try Stop again." });
    }
  };
  const fail = (reason: unknown) =>
    void stop(reason instanceof Error ? reason.message : String(reason));
  async function start() {
    verify();
    const request = await prepare(verify);
    verify();
    launching = runtimeAiAPI.createInvocation(request);
    const created = await launching;
    if (stopRequested || finished) return;
    const runId = created.invocationId;
    state = { ...state, runId };
    (
      request.privateAttachmentRun ??
      request.privateWorktreeRun ??
      request.privateScratchRun
    )?.verify();
    emit({ phase: "running", runId });
    unsubscribe = subscribeAgentsInvocation(created.eventsUrl, {
      onEvent(event) {
        if (finished || stopRequested) return;
        try {
          check();
        } catch (reason) {
          fail(reason);
          return;
        }
        if (event.type === "engine.items") {
          emit({ items: applyOutput(state.items, event.output) });
          return;
        }
        const message = reduceTurnMessage(state.message, event);
        if (endingEvents.has(event.type)) {
          state = { ...state, message };
          if (event.type === "invocation.completed" && !stopRequested) finish("completed");
          else if (event.type === "invocation.failed") finish("failed", event.error);
          else finish("stopped");
        } else if (message !== state.message) emit({ message });
      },
      onError: fail,
    });
    if (finished) unsubscribe();
  }
  update(state);
  void start().catch(fail);
  return () => stop();
}
