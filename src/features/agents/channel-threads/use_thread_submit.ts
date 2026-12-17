// Draft snapshots and explicit retry behavior adapted from T3 Code
// apps/web/src/components/chat/useComposerSend.ts at 3230a8a3 (MIT).
import { useLayoutEffect, useRef } from "react";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import {
  readThreadDraft,
  threadDraftKey,
  writeThreadDraft,
  type PromptStashEntry,
} from "@/features/agents/conversations/composer/prompt_stash";
import { composeReply } from "@/features/agents/conversations/view/reply_quote";
import { resolveChannelDevice, useChannelDevicesStore } from "./channel_hosting";
import { answerThreadApproval } from "./thread_answers";
import { newNonce, threadPromptLengthError } from "./thread_body";
import { runningRunId, sendThreadMessage, steerThreadTurn } from "./thread_runner";
import { useThreadStore } from "./thread_store";
import type { ThreadPlace } from "./thread_types";

type Reply = PromptStashEntry["reply"];

export interface ReviewedSend {
  prompt: string;
  deviceId: string;
  valid(): boolean;
}

interface SubmitTarget {
  accountId: string;
  place: ThreadPlace;
  canSend: boolean;
  queueRun?: string;
  agentId: string;
  hasFiles: boolean;
  reply: Reply;
  deny?: { run: string; request: string };
  clearDraft(): void;
  setReply(text: string, mine?: boolean, quotes?: NonNullable<Reply>["quotes"]): void;
  reportError(text: string): void;
}

function destination(channelId: string) {
  const devices = useChannelDevicesStore.getState();
  const picked = devices.pickedByChannel[channelId];
  const result = devices.byChannel[channelId];
  const route = result ? resolveChannelDevice(result, picked, devices.localDeviceId) : null;
  return route?.status === "selected" ? route.device.id : picked;
}

export function useThreadSubmit(target: SubmitTarget) {
  const { accountId, place, agentId, deny: approval } = target;
  const scope = threadDraftKey(accountId, place);
  const current = useRef<SubmitTarget | null>(null);
  const pending = useRef(new Set<string>());
  const lastFailure = useRef<{
    scope: string;
    prompt: string;
    nonce: string;
    generation: number;
  } | null>(null);
  const answered = useRef<string | null>(null);
  useLayoutEffect(() => {
    lastFailure.current = null;
  }, [accountId]);
  useLayoutEffect(() => {
    answered.current = null;
  }, [scope, approval?.run, approval?.request]);
  useLayoutEffect(() => {
    current.current = target;
    return () => {
      current.current = null;
    };
  });

  return async (explicitPrompt?: string, queueRun?: string, review?: ReviewedSend) => {
    const store = useMistyStore.getState();
    const input = current.current;
    if (
      !input?.canSend ||
      !accountId ||
      accountId !== store.accountId ||
      place.agentId !== agentId ||
      input.agentId !== agentId ||
      threadDraftKey(input.accountId, input.place) !== scope
    )
      return;
    const { deny, hasFiles, reply, reportError } = input;
    const fromDraft = explicitPrompt === undefined;
    const text = explicitPrompt ?? readThreadDraft(store, scope);
    if (!text.trim()) return;
    if (
      queueRun !== undefined &&
      (!fromDraft ||
        deny ||
        !queueRun ||
        input.queueRun !== queueRun ||
        runningRunId(place.threadId) !== queueRun)
    ) {
      reportError("The active turn changed. Review your message before sending.");
      return;
    }
    if (fromDraft && hasFiles) {
      reportError("Files can't be sent to a shared thread yet.");
      return;
    }
    if (deny && !fromDraft) {
      reportError("Answer the pending approval before starting another turn.");
      return;
    }
    const prompt = fromDraft ? composeReply(reply, text) : text;
    if (
      review &&
      (!fromDraft ||
        deny ||
        queueRun !== undefined ||
        prompt !== review.prompt ||
        runningRunId(place.threadId) ||
        !review.deviceId ||
        destination(place.channelId) !== review.deviceId ||
        !review.valid())
    ) {
      reportError("The draft or computer changed. Review the message again.");
      return;
    }
    const generation = useMistyDraftAttachments.getState().generation;
    const key = JSON.stringify([generation, scope, deny?.run, deny?.request ?? prompt]);
    if (pending.current.has(key) || answered.current === key) return;
    const sameAccount = () =>
      useMistyStore.getState().accountId === accountId &&
      useMistyDraftAttachments.getState().generation === generation;
    const active = () => {
      const next = current.current;
      return Boolean(
        next?.canSend &&
        next.agentId === agentId &&
        sameAccount() &&
        threadDraftKey(next.accountId, next.place) === scope,
      );
    };
    const restore = () => {
      if (!fromDraft || !sameAccount()) return;
      const state = useMistyStore.getState();
      if (readThreadDraft(state, scope)) return;
      // A newer message, a different tab's input or a reply selected during
      // delivery must never be replaced by a late network failure.
      const local = useMistyDraftAttachments.getState();
      if (local.replies[scope] || local.drafts[place.threadId]?.length) return;
      if (!active() || (state.queryScope && state.queryScope !== scope)) {
        useMistyStore.setState({
          threadDrafts: { ...state.threadDrafts, [scope]: reply?.quotes ? text : prompt },
        });
        if (reply?.quotes) input.setReply(reply.text, reply.mine, reply.quotes);
        return;
      }
      if (current.current?.hasFiles || (current.current?.reply && current.current.reply !== reply))
        return;
      useMistyStore.setState(writeThreadDraft(state, scope, text));
      if (reply?.quotes) input.setReply(reply.text, reply.mine, reply.quotes);
      else if (reply) input.setReply(reply.text, reply.mine);
    };

    pending.current.add(key);
    reportError("");
    let nonce: string | undefined;
    try {
      if (deny) {
        await answerThreadApproval(place, deny.run, deny.request, {
          decision: "deny_with_note",
          note: prompt,
        });
        if (active()) answered.current = key;
        if (
          active() &&
          readThreadDraft(useMistyStore.getState(), scope) === text &&
          current.current?.reply === reply
        )
          input.clearDraft();
        return;
      }
      const targetDeviceId = destination(place.channelId);
      const previous = lastFailure.current;
      const retry =
        previous?.generation === generation &&
        previous.scope === scope &&
        previous.prompt === prompt
          ? previous.nonce
          : useThreadStore
              .getState()
              .threads[place.threadId]?.pending.find(
                (item) => item.fromComposer && item.failed && item.text === prompt,
              )?.nonce;
      if (fromDraft) input.clearDraft();
      // A retry may have reached the server. Never steer it into a running
      // turn. The server de-duplicates both queued and sent messages by nonce.
      if (!review && !queueRun && !retry && (await steerThreadTurn(place, prompt))) return;
      if (!active() || current.current?.deny) {
        restore();
        return;
      }
      const invalid = threadPromptLengthError(prompt);
      if (invalid) {
        restore();
        reportError(invalid);
        return;
      }
      nonce = retry ?? newNonce("msg");
      const sent = await sendThreadMessage(place, agentId, prompt, { targetDeviceId, nonce });
      if (lastFailure.current?.nonce === nonce) lastFailure.current = null;
      if (review) {
        // Uncertain delivery must not be retried by a navigation action.
        const ack = sent?.message ?? sent?.queued;
        if (
          !ack?.id ||
          ack.client_nonce !== nonce ||
          ack.sender_user_id !== accountId ||
          ack.thread_id !== place.threadId ||
          !!sent.message === !!sent.queued ||
          (sent.message && sent.message.kind !== "person") ||
          (sent.queued && sent.queued.target_device_id !== review.deviceId)
        )
          return "unknown" as const;
        return sent.message ? ("sent" as const) : ("queued" as const);
      }
    } catch (reason) {
      if (nonce && sameAccount()) lastFailure.current = { scope, prompt, nonce, generation };
      if (!deny) restore();
      if (active()) reportError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      pending.current.delete(key);
    }
  };
}
