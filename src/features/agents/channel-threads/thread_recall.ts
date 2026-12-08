import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import type { OpenedMessage, ThreadPlace } from "./thread_types";

const batch = 100;
const noted = new Set<string>();

function recallOf(message: OpenedMessage) {
  const at = message.row.created_at;
  if (message.row.kind === "person" && message.text)
    return {
      id: message.row.id,
      role: "user",
      content: message.text,
      state: "completed",
      createdAt: at,
    };
  const turn = message.turn;
  if (message.row.kind !== "agent" || !turn?.done) return undefined;
  return {
    id: message.row.id,
    role: "assistant",
    content: turn.message.content,
    state: turn.message.state ?? "completed",
    createdAt: at,
  };
}

export function noteThreadRecall(place: ThreadPlace, messages: readonly OpenedMessage[]) {
  const account = agentAccountId();
  if (!account || !place.agentId || !hasTauriInternals()) return;
  const fresh: string[] = [];
  for (const message of messages) {
    if (message.failed) continue;
    const key = `${account}:${message.row.id}:${message.row.edited_at ?? ""}`;
    if (noted.has(key)) continue;
    const recall = recallOf(message);
    if (!recall) continue;
    noted.add(key);
    fresh.push(JSON.stringify(recall));
  }
  for (let at = 0; at < fresh.length; at += batch)
    void invoke("agent_chats_recall_note", {
      account,
      agent: place.agentId,
      conversation: place.threadId,
      messages: fresh.slice(at, at + batch),
    }).catch(() => undefined);
}

export function forgetThreadRecall(threadId: string) {
  const account = agentAccountId();
  if (!account || !hasTauriInternals()) return;
  void invoke("agent_chats_recall_forget", { account, conversation: threadId }).catch(
    () => undefined,
  );
}
