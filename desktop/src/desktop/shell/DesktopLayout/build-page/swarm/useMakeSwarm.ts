import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { chatHost } from "@/desktop/shell/DesktopLayout/build-page/list/chatFacts";
import { openSwarmStart } from "./startSwarm";
import { swarmOfChat, useSwarms } from "./useSwarms";

/** Makes the picked chats one swarm. Nothing while they can't be one. */
export function useMakeSwarm({
  threads,
  onOpen,
  onEnd,
}: {
  threads: readonly BuildThread[];
  onOpen(thread: BuildThread): void;
  onEnd(): void;
}): (() => void) | undefined {
  const deviceId = useCurrentDeviceId();
  const hosts = new Set(threads.map((thread) => chatHost(thread, deviceId)));
  const host = hosts.size === 1 ? [...hosts][0] : undefined;
  const swarms = useSwarms(host);
  const [thread, ...others] = threads;
  const fits =
    host !== undefined &&
    threads.length > 1 &&
    new Set(threads.map((item) => item.folderId)).size === 1 &&
    threads.every((item) => item.started && !swarmOfChat(swarms, item.id, host));
  if (!thread || !fits) return undefined;
  return () => {
    openSwarmStart({ thread, others, open: onOpen });
    onEnd();
  };
}
