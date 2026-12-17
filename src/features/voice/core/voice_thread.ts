import {
  channelHostingAPI,
  resolveChannelDevice,
  type AgentSent,
  type ThreadPlace,
} from "@/features/agents";
import { createPort } from "@/shared/lib/seams";

interface VoiceMessage {
  row: {
    id: string;
    thread_id: string;
    kind: string;
    client_nonce?: string;
    reply_to: string | null;
  };
  turn?: { done: boolean; message: { content: string } };
}

interface VoiceThread {
  open(channel: Omit<ThreadPlace, "threadId">): Promise<string | undefined>;
  selectedHost?(): string;
  ownDeviceId?(): Promise<string | null>;
  send(place: ThreadPlace, text: string, target?: string): Promise<AgentSent>;
  messages(threadId: string): readonly VoiceMessage[];
  subscribe(listener: () => void): () => void;
}

export const voiceThreadPort = createPort<VoiceThread>("voice thread");

export async function askHub(
  spaceId: string,
  hub: { conversation_id: string; agent_id: string },
  text: string,
  signal: AbortSignal,
): Promise<string> {
  if (signal.aborted) return "";
  const client = voiceThreadPort.get();
  const host = client.selectedHost?.();
  const channel = { spaceId, channelId: hub.conversation_id, projectId: "", agentId: hub.agent_id };
  const threadId = await client.open(channel);
  if (signal.aborted) return "";
  if (!threadId) throw new Error("Hub's chat isn't available.");
  // A host explicitly picked on the phone stays pinned even if asleep. Only
  // consult the channel's default when no specific host was chosen.
  let target = host;
  if (!target) {
    const [devices, ownDevice] = await Promise.all([
      channelHostingAPI.devices(spaceId, channel.channelId).catch(() => ({ devices: [] })),
      client.ownDeviceId?.().catch(() => null),
    ]);
    const route = resolveChannelDevice(devices, undefined, ownDevice);
    if (route.status === "selected") target = route.device.id;
  }
  if (signal.aborted) return "";
  const sent = await client.send({ ...channel, threadId }, text, target);
  return answerAfter(client, threadId, sent, signal);
}

// An earlier turn or another person's reply may finish while this request
// is queued. Only read aloud a completed response to this particular message.
export function answerAfter(
  client: Pick<VoiceThread, "messages" | "subscribe">,
  threadId: string,
  sent: AgentSent,
  signal: AbortSignal,
): Promise<string> {
  const nonce = sent.queued?.client_nonce;
  if (signal.aborted || (!sent.message?.id && !nonce)) return Promise.resolve("");
  return new Promise((resolve) => {
    const finish = (answer: string) => {
      unsubscribe();
      signal.removeEventListener("abort", abandon);
      resolve(answer.trim());
    };
    const abandon = () => finish("");
    const read = () => {
      const messages = client.messages(threadId);
      const id =
        sent.message?.id ??
        messages.find(
          ({ row }) =>
            row.thread_id === threadId && row.kind === "person" && row.client_nonce === nonce,
        )?.row.id;
      if (!id) return;
      const answer = messages.find(
        ({ row, turn }) =>
          row.thread_id === threadId && row.kind === "agent" && row.reply_to === id && turn?.done,
      )?.turn?.message.content;
      if (answer !== undefined) finish(answer);
    };
    const unsubscribe = client.subscribe(read);
    signal.addEventListener("abort", abandon);
    read();
  });
}
