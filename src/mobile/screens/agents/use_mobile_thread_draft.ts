import { notify } from "@misty/ui";
import { threadPromptLengthError } from "@/features/agents";
import { errorText } from "@/shared/lib/format";
import { sendMobileThreadMessage, useMobileAgentThreadsStore } from "./mobile_agent_threads";

// Keep drafts in this signed-in session only. The selected thread can change
// while a request is in flight, so finish the exact attempted delivery.
export function useMobileThreadDraft({
  me,
  spaceId,
  channelId,
  threadId,
  targetDeviceId,
  canSend,
}: {
  me: string;
  spaceId: string;
  channelId: string;
  threadId: string;
  targetDeviceId?: string;
  canSend: boolean;
}) {
  const key = JSON.stringify([me, spaceId, channelId, threadId]);
  const entry = useMobileAgentThreadsStore((state) => state.drafts[key]);
  const generation = useMobileAgentThreadsStore((state) => state.generation);
  const draft = entry?.text ?? "";
  const invalid = threadPromptLengthError(draft.trim());
  const setDraft = (text: string) => {
    if (!me || !canSend) return;
    useMobileAgentThreadsStore.setState((state) => {
      if (state.generation !== generation || state.drafts[key]?.sending) return state;
      const drafts = { ...state.drafts };
      if (text) drafts[key] = { threadId, text };
      else delete drafts[key];
      return { drafts };
    });
  };
  const send = async () => {
    const state = useMobileAgentThreadsStore.getState();
    const text = draft.trim();
    if (
      !me ||
      !canSend ||
      !entry ||
      !text ||
      invalid ||
      entry.sending ||
      state.generation !== generation ||
      state.drafts[key] !== entry
    )
      return;
    const nonce = entry.nonce ?? `msg_${crypto.randomUUID()}`;
    const attempted = { ...entry, nonce, sending: true };
    useMobileAgentThreadsStore.setState({ drafts: { ...state.drafts, [key]: attempted } });
    let failure: string | undefined;
    try {
      await sendMobileThreadMessage(spaceId, channelId, threadId, text, targetDeviceId, nonce);
    } catch (reason) {
      failure = errorText(reason);
    }
    const latest = useMobileAgentThreadsStore.getState();
    if (latest.generation !== generation || latest.drafts[key] !== attempted) return;
    const drafts = { ...latest.drafts };
    if (failure !== undefined) drafts[key] = { ...entry, nonce };
    else delete drafts[key];
    useMobileAgentThreadsStore.setState({ drafts });
    if (failure !== undefined) notify({ message: failure, tone: "error" });
  };
  return { draft, setDraft, send, invalid, sending: Boolean(entry?.sending) };
}
