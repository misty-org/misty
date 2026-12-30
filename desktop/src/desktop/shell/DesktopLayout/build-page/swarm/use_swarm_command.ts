import { useCurrentDeviceId } from "@/features/account/remote_devices";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { chatHost } from "@/desktop/shell/DesktopLayout/build-page/list/chat_facts";
import { openSwarmStart } from "./start_swarm";
import { openSwarmTool } from "./swarm_part";
import { useChatSwarm } from "./use_swarms";

/** Starts a swarm from a chat, or shows the one it is in. Nothing when the chat can't have one now. */
export function useSwarmCommand(thread: BuildThread): (() => void) | undefined {
  const host = chatHost(thread, useCurrentDeviceId());
  const place = useChatSwarm(thread.id, host);
  if (place) return () => openSwarmTool("plan");
  if (host === undefined || parseRemoteFolder(thread.checkoutPath)?.kind === "ssh")
    return undefined;
  return () => openSwarmStart({ thread, others: [] });
}
