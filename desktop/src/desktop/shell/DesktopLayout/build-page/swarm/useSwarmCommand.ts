import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { parseRemoteFolder } from "@misty/work/project/remoteFolder";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { chatHost } from "@/desktop/shell/DesktopLayout/build-page/list/chatFacts";
import { openSwarmStart } from "./startSwarm";
import { openSwarmTool } from "./swarmPart";
import { useChatSwarm } from "./useSwarms";

/** Starts a swarm from a chat, or shows the one it is in. Nothing when the chat can't have one now. */
export function useSwarmCommand(thread: BuildThread): (() => void) | undefined {
  const host = chatHost(thread, useCurrentDeviceId());
  const place = useChatSwarm(thread.id, host);
  if (place) return () => openSwarmTool("plan");
  if (host === undefined || parseRemoteFolder(thread.checkoutPath)?.kind === "ssh")
    return undefined;
  return () => openSwarmStart({ thread, others: [] });
}
