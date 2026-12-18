import { threadAPI } from "./thread_api";
import { threadTitle } from "./thread_body";
import { forgetThreadRecall } from "./thread_recall";
import { forgetThread, loadChannel, type ChannelPlace } from "./thread_store";
import { unbindThreadWorktree } from "./thread_orchestration";
import type { AgentThreadRow, ThreadPlace } from "./thread_types";

export async function createThread(
  channel: ChannelPlace,
  choice: { title: string; open: boolean; members: string[] },
  current?: () => boolean,
): Promise<AgentThreadRow> {
  const thread = await threadAPI.create(channel.spaceId, channel.channelId, {
    open: choice.open,
    ...(threadTitle(choice.title) ? { title: threadTitle(choice.title) } : {}),
    ...(choice.open ? {} : { members: choice.members }),
  });
  if (!current || current()) await loadChannel(channel);
  return thread;
}

export async function renameThread(place: ThreadPlace, title: string) {
  await threadAPI.update(place.spaceId, place.channelId, place.threadId, {
    title: threadTitle(title),
  });
  await loadChannel(place);
}

export async function deleteThread(place: ThreadPlace, scope?: string) {
  await threadAPI.remove(place.spaceId, place.channelId, place.threadId);
  forgetThread(place.threadId);
  forgetThreadRecall(place.threadId);
  if (scope) unbindThreadWorktree(scope, place.threadId);
  await loadChannel(place);
}

export async function leaveThread(place: ThreadPlace, me: string, scope?: string) {
  await threadAPI.setMember(place.spaceId, place.channelId, place.threadId, me, false);
  forgetThread(place.threadId);
  forgetThreadRecall(place.threadId);
  if (scope) unbindThreadWorktree(scope, place.threadId);
  await loadChannel(place);
}

export const threadTitleOf = (title: string | undefined, main: boolean) =>
  title?.trim() || (main ? "" : "New thread");
