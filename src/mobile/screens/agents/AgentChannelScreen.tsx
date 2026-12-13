import { useEffect, useMemo, useState } from "react";
import {
  BookOpen,
  Laptop,
  ListTree,
  MoreHorizontal,
  Settings,
  SlidersHorizontal,
} from "lucide-react";
import {
  Badge,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  ErrorState,
  IconButton,
  LargeTitleHeader,
  LockedPane,
  MenuItem,
  MenuTrigger,
  PaneLoading,
  Separator,
  StackPage,
  Text,
  useHideTabBar,
} from "@misty/ui";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  mainComputerOf,
  useAuth,
  useRemoteDevicesStore,
} from "@/features/account";
import {
  channelLock,
  channelLockMarks,
  channelLockTitle,
  engineDisplayName,
  standInAgent,
} from "@/features/agents";
import {
  AgentChannelClosed,
  loadSpaceMembers,
  useSpacesStore,
  type SpaceConversation,
} from "@/features/spaces";
import { useMobileSpaceAgents, useSpaceAgent } from "@/mobile/shell/space_agents";
import { RemoteHostSheet, ThreadSwitcherSheet } from "./AgentChannelSheets";
import { AgentSettingsSheet, ChannelMemorySheet } from "./AgentChannelSettingsSheets";
import { AgentThreadView } from "./AgentThreadView";
import {
  installMobileThreadRealtime,
  loadMobileChannelThreads,
  mobileThreadTitle,
  useMobileAgentThreadsStore,
} from "./mobile_agent_threads";

export function AgentChannelScreen({
  conversation,
  threadId: initialThreadId,
}: {
  conversation: SpaceConversation;
  threadId?: string;
}) {
  useHideTabBar();

  const { user } = useAuth();
  const me = user?.id ?? "";
  const myName = user?.username ?? "";

  const { loaded: agentLoaded, agent: loadedAgent } = useSpaceAgent(
    conversation.space_id,
    conversation.agent_id,
  );
  const members = useSpacesStore((state) => state.membersBySpace[conversation.space_id]);
  const devices = useRemoteDevicesStore((state) => state.devices);
  const loadDevices = useRemoteDevicesStore((state) => state.load);
  const channelState = useMobileAgentThreadsStore((state) => state.channels[conversation.id]);

  const [selectedHostId, setSelectedHostId] = useState("");
  const [selectedThreadId, setSelectedThreadId] = useState(initialThreadId ?? "");
  const [hostSheetOpen, setHostSheetOpen] = useState(false);
  const [threadsSheetOpen, setThreadsSheetOpen] = useState(false);
  const [memorySheetOpen, setMemorySheetOpen] = useState(false);
  const [settingsSheetOpen, setSettingsSheetOpen] = useState(false);

  const unavailable =
    conversation.agent_unavailable ?? (conversation.agent_id ? undefined : "removed");

  const standIn = useMemo(
    () => (unavailable && !loadedAgent ? standInAgent(conversation.space_id, conversation) : undefined),
    [unavailable, loadedAgent, conversation],
  );
  const agent = loadedAgent ?? standIn;

  useEffect(() => {
    installRemoteControlRealtime();
    installMobileThreadRealtime();
    void loadDevices();
  }, [loadDevices]);

  useEffect(() => {
    if (!members) void loadSpaceMembers(conversation.space_id).catch(() => undefined);
  }, [members, conversation.space_id]);

  useEffect(() => {
    if (!conversation.readable) return;
    if (conversation.agent_id || unavailable) {
      void loadMobileChannelThreads(conversation.space_id, conversation.id);
    }
  }, [conversation.readable, conversation.space_id, conversation.id, conversation.agent_id, unavailable]);

  useEffect(() => {
    if (initialThreadId) setSelectedThreadId(initialThreadId);
  }, [initialThreadId]);

  const computers = useMemo(() => computerDevicesOf(devices), [devices]);
  const activeHost = useMemo(() => {
    if (selectedHostId) {
      const picked = computers.find((c) => c.id === selectedHostId);
      if (picked) return picked;
    }
    return mainComputerOf(devices);
  }, [computers, devices, selectedHostId]);

  const onlineComputers = useMemo(
    () => computers.filter((c) => c.online && c.remote_control),
    [computers],
  );
  const canDispatchRemotely = Boolean(
    (activeHost?.online && activeHost.remote_control) || onlineComputers.length > 0,
  );

  const threads = useMemo(() => channelState?.threads ?? [], [channelState?.threads]);
  const activeThread = useMemo(
    () =>
      threads.find((item) => item.id === selectedThreadId) ??
      threads.find((item) => item.main) ??
      threads[0],
    [threads, selectedThreadId],
  );

  const nameOf = useMemo(
    () => (userId: string) => {
      if (!userId) return "Someone";
      if (userId === me) return myName || "You";
      return members?.find((member) => member.user_id === userId)?.name || "Someone";
    },
    [me, myName, members],
  );

  const versionOf = useMemo(
    () => (userId: string) =>
      members?.find((member) => member.user_id === userId)?.avatar_version ?? undefined,
    [members],
  );

  const permissions = conversation.permissions;
  const canSend = !unavailable && (!permissions || permissions.includes("messages.write"));
  const canManage = Boolean(permissions?.includes("channels.manage"));
  const canApprove = Boolean(
    permissions?.includes("agents.approve") || permissions?.includes("administrator"),
  );
  const canEditAgent = Boolean(agent && !unavailable && (!agent.owner_user_id || agent.owner_user_id === me));

  if (!conversation.readable) {
    return (
      <StackPage className="flex flex-col overflow-hidden">
        <LargeTitleHeader title={conversation.title} />
        <AgentChannelClosed projectName={conversation.project_name} />
      </StackPage>
    );
  }

  const lockReason = unavailable
    ? null
    : channelLock(
        {
          engine: agent?.engine ?? "",
          engineState: "ready",
          projectMember: conversation.project_member,
          projectName: conversation.project_name,
        },
        "phone",
      );

  const isLocked = Boolean(
    lockReason &&
      (lockReason.kind === "project" || (lockReason.kind === "phone" && !canDispatchRemotely)),
  );

  const engineLabel = lockReason?.engine ? engineDisplayName(lockReason.engine) : "";

  const hostStatus = !activeHost
    ? "No computer signed in"
    : !activeHost.remote_control
      ? `${activeHost.name || "Computer"}, remote control off`
      : activeHost.online
        ? `Remote host: ${activeHost.name || "Computer"}`
        : `${activeHost.name || "Computer"} is asleep`;

  const headerTitle =
    activeThread && !activeThread.main
      ? `${conversation.title}, ${mobileThreadTitle(activeThread)}`
      : conversation.title;

  const headerActions = (
    <div className="flex items-center gap-1">
      <IconButton label="Threads" onClick={() => setThreadsSheetOpen(true)}>
        <ListTree />
      </IconButton>
      <DropdownMenu>
        <MenuTrigger label="Channel actions" icon={MoreHorizontal} iconOnly />
        <DropdownMenuContent align="end" aria-label={conversation.title}>
          <MenuItem
            icon={<ListTree />}
            label="Threads"
            onSelect={() => setThreadsSheetOpen(true)}
          />
          <MenuItem
            icon={<Laptop />}
            label="Remote computer"
            onSelect={() => setHostSheetOpen(true)}
          />
          {!unavailable ? (
            <MenuItem
              icon={<BookOpen />}
              label="Channel memory"
              onSelect={() => setMemorySheetOpen(true)}
            />
          ) : null}
          {!unavailable && agent ? (
            <MenuItem
              icon={<Settings />}
              label="Agent settings"
              onSelect={() => setSettingsSheetOpen(true)}
            />
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );

  let content;
  if (!agent && !agentLoaded && !unavailable) {
    content = <PaneLoading label="Loading the agent" />;
  } else if (!agent) {
    content = <EmptyState title="This channel's agent isn't available" />;
  } else if (isLocked && lockReason) {
    content = (
      <div className="relative min-h-0 min-w-0 max-w-full flex-1 overflow-hidden">
        <LockedPane
          title={channelLockTitle(lockReason, engineLabel)}
          marks={channelLockMarks(lockReason)}
        >
          {lockReason.kind === "phone" ? (
            <div className="flex w-full min-w-0 max-w-full flex-wrap justify-center gap-2">
              {computers.length > 0 ? (
                <Button variant="primary" onClick={() => setHostSheetOpen(true)}>
                  Choose remote computer
                </Button>
              ) : null}
              <Button variant="secondary" onClick={() => void loadDevices()}>
                Refresh computers
              </Button>
            </div>
          ) : null}
        </LockedPane>
      </div>
    );
  } else if (!channelState || (channelState.loading && !channelState.loaded)) {
    content = <PaneLoading label="Loading the threads" />;
  } else if (channelState.error && threads.length === 0) {
    content = (
      <ErrorState
        title="This channel couldn't load"
        line={channelState.error}
        action={{
          label: "Try again",
          onClick: () => void loadMobileChannelThreads(conversation.space_id, conversation.id),
        }}
      />
    );
  } else if (!activeThread) {
    content = (
      <EmptyState
        title="No threads in this channel"
        action={
          !unavailable
            ? { label: "Threads", onClick: () => setThreadsSheetOpen(true) }
            : undefined
        }
      />
    );
  } else {
    content = (
      <AgentThreadView
        key={activeThread.id}
        spaceId={conversation.space_id}
        channelId={conversation.id}
        thread={activeThread}
        agent={agent}
        me={me}
        canSend={canSend}
        canApprove={canApprove}
        unavailable={unavailable}
        nameOf={nameOf}
        versionOf={versionOf}
      />
    );
  }

  return (
    <StackPage className="flex flex-col overflow-hidden">
      <LargeTitleHeader title={headerTitle} actions={headerActions} />

      <div className="flex shrink-0 items-center justify-between gap-2 px-3 py-1.5">
        <div className="flex min-w-0 items-center gap-1.5">
          <Laptop className="shrink-0" />
          <Text size="caption" tone="muted">
            {hostStatus}
          </Text>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {activeHost?.online && activeHost.remote_control ? <Badge>Online</Badge> : null}
          {computers.length > 0 ? (
            <IconButton label="Choose remote computer" onClick={() => setHostSheetOpen(true)}>
              <SlidersHorizontal />
            </IconButton>
          ) : null}
        </div>
      </div>

      <Separator />

      <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">{content}</div>

      <RemoteHostSheet
        open={hostSheetOpen}
        onOpenChange={setHostSheetOpen}
        computers={computers}
        activeHost={activeHost}
        onSelect={setSelectedHostId}
      />

      {agent ? (
        <ThreadSwitcherSheet
          open={threadsSheetOpen}
          onOpenChange={setThreadsSheetOpen}
          spaceId={conversation.space_id}
          channelId={conversation.id}
          agent={agent}
          threads={threads}
          activeThreadId={activeThread?.id ?? ""}
          me={me}
          canManage={canManage}
          canCreate={!unavailable && canSend}
          onSelectThread={setSelectedThreadId}
        />
      ) : null}

      {!unavailable ? (
        <ChannelMemorySheet
          open={memorySheetOpen}
          onOpenChange={setMemorySheetOpen}
          spaceId={conversation.space_id}
          channelId={conversation.id}
          ownerHandle={myName}
          canWrite={canSend}
        />
      ) : null}

      {!unavailable && agent ? (
        <AgentSettingsSheet
          open={settingsSheetOpen}
          onOpenChange={setSettingsSheetOpen}
          spaceId={conversation.space_id}
          agent={agent}
          projectName={conversation.project_name}
          canEdit={canEditAgent}
          onSaved={() => void useMobileSpaceAgents.getState().load(conversation.space_id)}
        />
      ) : null}
    </StackPage>
  );
}
