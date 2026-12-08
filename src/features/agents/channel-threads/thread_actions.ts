import { threadAPI } from "./thread_api";
import { sealJSON } from "./thread_seal";
import { forgetThreadRecall } from "./thread_recall";
import { forgetThread, loadChannel, threadPlaceOf, type ChannelPlace } from "./thread_store";
import type { AgentThreadRow, ThreadMetaBody, ThreadPlace } from "./thread_types";

async function sealTitle(place: ThreadPlace, title: string) {
  const body: ThreadMetaBody = { v: 1, title };
  return sealJSON(place, { kind: "meta" }, body);
}

export async function createThread(
  channel: ChannelPlace,
  choice: { title: string; open: boolean; members: string[] },
): Promise<AgentThreadRow> {
  const thread = await threadAPI.create(channel.spaceId, channel.channelId, {
    open: choice.open,
    ...(choice.open ? {} : { members: choice.members }),
  });
  if (choice.title) {
    const sealed = await sealTitle(threadPlaceOf(thread, channel), choice.title);
    await threadAPI
      .update(channel.spaceId, channel.channelId, thread.id, sealed)
      .catch(() => undefined);
  }
  await loadChannel(channel);
  return thread;
}

export async function renameThread(place: ThreadPlace, title: string) {
  const sealed = await sealTitle(place, title);
  await threadAPI.update(place.spaceId, place.channelId, place.threadId, sealed);
  await loadChannel(place);
}

export async function deleteThread(place: ThreadPlace) {
  await threadAPI.remove(place.spaceId, place.channelId, place.threadId);
  forgetThread(place.threadId);
  forgetThreadRecall(place.threadId);
  await loadChannel(place);
}

export async function leaveThread(place: ThreadPlace, me: string) {
  await threadAPI.setMember(place.spaceId, place.channelId, place.threadId, me, false);
  forgetThread(place.threadId);
  forgetThreadRecall(place.threadId);
  await loadChannel(place);
}

export const threadTitleOf = (title: string | undefined, main: boolean) =>
  title?.trim() || (main ? "" : "New thread");
