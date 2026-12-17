// A live personal renderer can offer availability checks only for an
// explicitly private, owned channel. This hint grants no access to a vault.
import type { AiInvocationRequest } from "./invocation_types";

type Place = { spaceId: string; channelId: string; threadId: string; agentId: string };
const active = new Map<string, Set<symbol>>();

function key(account: string, place: Place) {
  return JSON.stringify([account, place.spaceId, place.channelId, place.threadId, place.agentId]);
}
export function registerPrivateCheck(account: string, place: Place) {
  const id = key(account, place);
  const mark = Symbol();
  const entries = active.get(id) ?? new Set<symbol>();
  entries.add(mark);
  active.set(id, entries);
  return () => {
    entries.delete(mark);
    if (!entries.size && active.get(id) === entries) active.delete(id);
  };
}
export function acceptsPrivateCheck(account: string, input: AiInvocationRequest) {
  const { spaceId, channelId, conversationId: threadId, agentId } = input;
  if (
    !account ||
    !spaceId ||
    !channelId ||
    !threadId ||
    !agentId ||
    !input.windowLabel ||
    input.trigger !== "message" ||
    input.executionMode !== "user" ||
    input.delegatedFrom ||
    !input.originDeviceId ||
    input.computerUse ||
    input.hosted ||
    input.parentRunId ||
    input.taskId ||
    input.privateAttachmentRun ||
    input.privateWorktreeRun ||
    input.privateScratchRun
  )
    return false;
  return active.has(key(account, { spaceId, channelId, threadId, agentId }));
}
