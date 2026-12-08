import { invoke } from "@/native/invoke";

const toBase64 = (bytes: Uint8Array) => {
  let text = "";
  for (let at = 0; at < bytes.length; at += 0x8000)
    text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
};

const fromBase64 = (text: string) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

export interface AgentThreadTarget {
  projectId: string;
  channelId: string;
  threadId: string;
}

export type AgentThreadPart =
  | { kind: "meta" }
  | { kind: "session"; version: number }
  | { kind: "message" | "turn" | "queue" | "live"; nonce: string };

export interface SealedAgentThreadPart {
  epoch: number;
  sealed: string;
}

const threadPartArgs = (target: AgentThreadTarget, part: AgentThreadPart) => ({
  projectId: target.projectId,
  channelId: target.channelId,
  threadId: target.threadId,
  part: part.kind,
  nonce: part.kind === "meta" ? null : part.kind === "session" ? String(part.version) : part.nonce,
});

export function agentThreadSeal(
  target: AgentThreadTarget,
  part: AgentThreadPart,
  plain: Uint8Array,
  fresh = false,
): Promise<SealedAgentThreadPart> {
  return invoke<SealedAgentThreadPart>("agent_thread_seal", {
    ...threadPartArgs(target, part),
    plain: toBase64(plain),
    fresh,
  });
}

export async function agentThreadOpen(
  target: AgentThreadTarget,
  part: AgentThreadPart,
  sealed: string,
): Promise<Uint8Array> {
  return fromBase64(await invoke<string>("agent_thread_open", { ...threadPartArgs(target, part), sealed }));
}

