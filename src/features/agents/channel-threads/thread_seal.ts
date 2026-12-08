import {
  agentThreadOpen,
  agentThreadSeal,
  type AgentThreadPart,
  type AgentThreadTarget,
  type SealedAgentThreadPart,
} from "@/features/spaces";
import type { ThreadPlace } from "./thread_types";

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export const targetOf = (place: ThreadPlace): AgentThreadTarget => ({
  projectId: place.projectId,
  channelId: place.channelId,
  threadId: place.threadId,
});

export function sealJSON(
  place: ThreadPlace,
  part: AgentThreadPart,
  value: unknown,
): Promise<SealedAgentThreadPart> {
  return agentThreadSeal(targetOf(place), part, encoder.encode(JSON.stringify(value)));
}

export async function openJSON<T>(
  place: ThreadPlace,
  part: AgentThreadPart,
  sealed: string,
): Promise<T> {
  return JSON.parse(decoder.decode(await agentThreadOpen(targetOf(place), part, sealed))) as T;
}

export function byteSize(value: unknown): number {
  return encoder.encode(JSON.stringify(value)).length;
}

function shrinkValue(value: unknown, most: number): unknown {
  if (typeof value === "string") return value.length > most ? value.slice(0, most) : value;
  if (Array.isArray(value)) return value.map((item) => shrinkValue(item, most));
  if (value && typeof value === "object")
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([key, item]) => [
        key,
        shrinkValue(item, most),
      ]),
    );
  return value;
}

export function shrinkToFit<T>(value: T, budget: number): T | null {
  if (byteSize(value) <= budget) return value;
  for (const most of [32_000, 8_000, 2_000, 500, 120]) {
    const shrunk = shrinkValue(value, most) as T;
    if (byteSize(shrunk) <= budget) return shrunk;
  }
  return null;
}

export const newNonce = (prefix: string) => `${prefix}_${crypto.randomUUID()}`;
