import {
  sidePrompt,
  sideScope,
  updateSideDraft,
  useSideDrafts,
  type SideChatTarget,
} from "@/features/agents/conversations/view/side_chat_drafts";
import { useSideThread } from "@/features/agents/conversations/view/side_thread";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { createThread } from "@/features/agents/channel-threads/thread_actions";
import { newNonce, threadPromptLengthError } from "@/features/agents/channel-threads/thread_body";
import { privateAgentChannel } from "@/features/agents/channel-threads/private_agent_channel";
import { findThreadPlace } from "@/features/agents/channel-threads/thread_store";
import { sendThreadMessage } from "@/features/agents/channel-threads/thread_runner";
import {
  useChannelDevicesStore,
  resolveChannelDevice,
} from "@/features/agents/channel-threads/channel_hosting";

export function sideChatPlace(target: SideChatTarget, id: string) {
  const found = findThreadPlace(id);
  const { origin } = target;
  if (
    !found ||
    found.spaceId !== origin.spaceId ||
    found.channelId !== origin.channelId ||
    found.projectId !== origin.projectId ||
    found.agentId !== origin.agentId
  )
    return;
  return found;
}

async function verifyPrivate(target: SideChatTarget) {
  const { origin, account } = target;
  const { conversations } = await spacesGateway.get().conversations(origin.spaceId);
  const allowed = conversations.some(
    (channel) =>
      channel.id === origin.channelId &&
      channel.agent_id === origin.agentId &&
      privateAgentChannel(channel, origin.spaceId, account),
  );
  if (!allowed) throw new Error("This side chat is no longer private. Your message was not sent.");
}

// A single explicit submission can cross two network boundaries. Retain the
// issued thread id on failure, and use the same nonce for an unchanged retry.
export async function sendSideChat(
  target: SideChatTarget,
  threadId: string | undefined,
  stillOpen: () => boolean,
) {
  const { origin, account } = target;
  const scope = sideScope(target, threadId);
  const draft = useSideDrafts.getState().drafts[scope];
  if (!account || !target.writable || !draft?.text.trim() || draft.pending || !stillOpen()) return;
  const current = () => account === agentAccountId() && sideScope(target, threadId) === scope;
  const check = () => {
    if (!current() || !stillOpen() || !sideChatPlace(target, origin.threadId))
      throw new Error("Reopen the original agent thread to send this message.");
  };
  check();
  const prompt = sidePrompt(draft);
  const invalid = threadPromptLengthError(prompt);
  if (invalid) throw new Error(invalid);
  if (draft.quotes.length && !target.single)
    throw new Error("Open a private side chat to use an excerpt.");
  const nonce = draft.retry?.prompt === prompt ? draft.retry.nonce : newNonce("msg");
  const devices = useChannelDevicesStore.getState();
  const picked = devices.pickedByChannel[origin.channelId];
  const result = devices.byChannel[origin.channelId];
  const route = result ? resolveChannelDevice(result, picked, devices.localDeviceId) : null;
  const targetDeviceId = route?.status === "selected" ? route.device.id : picked;
  let pending = { ...draft, pending: true, retry: { prompt, nonce } };
  updateSideDraft(scope, pending);
  try {
    if (target.single) await verifyPrivate(target);
    check();
    if (!threadId && !pending.created) {
      const made = await createThread(origin, {
        title: "Side chat",
        open: false,
        members: [account],
      });
      if (
        made.space_id !== origin.spaceId ||
        made.conversation_id !== origin.channelId ||
        !made.id ||
        made.main
      )
        throw new Error("The new side chat could not be verified.");
      pending = { ...pending, created: made.id };
      if (current()) updateSideDraft(scope, pending);
      check();
      if (target.single) await verifyPrivate(target);
    }
    check();
    const id = threadId ?? pending.created;
    const place = id && sideChatPlace(target, id);
    if (!place || place.threadId === origin.threadId)
      throw new Error("This side chat isn’t available. Reopen the original agent thread.");
    await sendThreadMessage(place, origin.agentId, prompt, { nonce, targetDeviceId });
    if (!current()) return;
    updateSideDraft(scope, undefined);
    if (!threadId && stillOpen())
      useSideThread
        .getState()
        .show({ kind: "thread", conversationId: origin.threadId, threadId: place.threadId });
  } catch (error) {
    if (current()) updateSideDraft(scope, { ...pending, pending: false });
    throw error;
  }
}
