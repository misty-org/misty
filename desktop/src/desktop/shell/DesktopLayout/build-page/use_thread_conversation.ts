import { useMemo } from "react";
import { useHostsStore } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remote_devices";
import { resolveBuildThreadHostState, type BuildThread } from "./build_threads";
import { useOlderMessages } from "./composer/chat_outline";
import { useWorkspaceStructuredSession } from "./workspaces/use_workspace_structured_session";
import type { workspaceAgentProfile } from "./workspaces/workspace_agent_profile";
import type { TerminalAgentId } from "@/features/agents";

/** A thread's messages and turns, and whether they can only be read because its computer is offline. */
export function useThreadConversation({
  scope,
  thread,
  viewerUserId,
  profile,
  engine,
  engineLabel,
  folder,
  spaceId,
}: {
  scope: string;
  thread: BuildThread;
  viewerUserId: string;
  profile: ReturnType<typeof workspaceAgentProfile>;
  engine?: TerminalAgentId;
  engineLabel: string;
  folder?: string;
  spaceId?: string;
}) {
  const hostDevices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  const threadHostState = useMemo(
    () => resolveBuildThreadHostState(thread, currentDeviceId, hostDevices),
    [currentDeviceId, hostDevices, thread],
  );
  const offlineReadOnly = threadHostState.offline;

  const savedIn =
    offlineReadOnly || thread.remoteOnly
      ? "server"
      : thread.started
        ? thread.startedBy
          ? "server"
          : "here"
        : "nowhere";
  const structured = useWorkspaceStructuredSession({
    conversationId: thread.id,
    workspaceId: thread.id,
    title: thread.title,
    folder,
    spaceId,
    scope,
    viewerUserId,
    viewerName: "You",
    agentProfile: profile,
    agentLabel: engineLabel,
    engine,
    registrySessionId: thread.id,
    conversationName: thread.title,
    savedIn,
  });
  const older = useOlderMessages({
    account: viewerUserId,
    conversationId: thread.id,
    savedIn,
    hasOlder: structured.hasOlder,
    loadOlder: structured.loadOlder,
  });

  return { threadHostState, offlineReadOnly, structured, older };
}
