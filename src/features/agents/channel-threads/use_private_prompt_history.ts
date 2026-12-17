import { useStableCallback } from "@/shared/hooks/use_stable_callback";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { loadOlder, useThreadStore } from "./thread_store";
import type { ThreadPlace } from "./thread_types";
import { buildComposerPromptHistoryEntries } from "@/features/agents/conversations/composer/thread_prompt_history";
export function usePrivatePromptHistory(
  place: ThreadPlace,
  accountId: string,
  me: string,
  enabled: boolean,
) {
  return useStableCallback(() => {
    const current = useThreadStore.getState().threads[place.threadId];
    if (
      !enabled ||
      !current ||
      current.place.spaceId !== place.spaceId ||
      current.place.channelId !== place.channelId ||
      current.place.agentId !== place.agentId ||
      useMistyStore.getState().accountId !== accountId
    )
      return { entries: [] };
    return {
      entries: buildComposerPromptHistoryEntries(current.messages, place.threadId, me),
      loadEarlier: current.hasOlder ? () => loadOlder(place) : undefined,
    };
  });
}
