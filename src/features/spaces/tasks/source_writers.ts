// A T3 dedicated writer or guide maps to a Misty private thread, which owns
// the local CLI and model selection. Cache opaque references only. Every use
// must match the fresh, verified private-thread list for this Space.
import type { LocalAgentDraftTarget } from "@/features/agents";
import { mutateState, readDeviceState } from "@/features/settings";

export type Writers = { writer?: string; guide?: string };
export function writerKey(owner: string, spaceId: string) {
  return "git-writers.v1:" + JSON.stringify([owner, spaceId]);
}
export function writerId(target: LocalAgentDraftTarget) {
  return JSON.stringify([target.agentId, target.channelId, target.threadId]);
}
function normalize(saved: Writers | null) {
  const clean = (id?: string) => (typeof id === "string" && id.length <= 512 && id) || undefined;
  return { writer: clean(saved?.writer), guide: clean(saved?.guide) };
}
export async function readWriters(key: string) {
  return normalize((await readDeviceState<Writers>(key)).state);
}
export async function saveWriters(key: string, previous: Writers, next: Writers) {
  return mutateState<Writers>(
    key,
    () => ({}),
    (current) => {
      const before = normalize(current);
      if (before.writer !== previous.writer || before.guide !== previous.guide)
        throw Error("Another window changed the defaults.");
      return normalize(next);
    },
  );
}
