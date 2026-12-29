import { useEffect, useMemo, useRef, useState } from "react";
import { MoreHorizontal, Plus, Wrench } from "lucide-react";
import {
  ChannelHeader,
  ChannelWelcome,
  ComposerDock,
  composerScrollClass,
  DropdownMenu,
  DropdownMenuContent,
  ErrorState,
  IconButton,
  MenuTrigger,
  PaneLoading,
  TabStrip,
  type ActionBarItem,
} from "@misty/ui";
import { AgentAvatar, chatToolInfo, sidePanelShown, useSidePanel } from "@/features/agents";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  AgentConversationTranscript,
  ProjectFolder,
  TurnAnswersContext,
} from "@/features/agents/transcript";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import type { Space } from "@/features/spaces";
import { useTranscriptScroll } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_transcript_scroll";
import { appendSessionDraft } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_session_draft";
import { replyInChat } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_chat_reply";
import { workspaceAgentProfile } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_agent_profile";
import { memberOf, type SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { JoinDialog } from "./JoinChecklist";
import { SharedActivity } from "./SharedActivity";
import { ReadOnlyBar, StoppedBar } from "./SharedBars";
import { SharedComposer } from "./SharedComposer";
import { OnlineFaces } from "./SharedFaces";
import { SharedQueue } from "./SharedQueue";
import { SharedWorkspaceDialog } from "./SharedWorkspaceDialogs";
import { SharedWorkspaceMenu } from "./SharedWorkspaceMenu";
import { SharedWorkspaceTools } from "./SharedWorkspaceTools";
import {
  changeSharedWorkspace,
  mayManage,
  useSharedDialogs,
  type SharedAction,
} from "./shared_actions";
import { useSpacePeople } from "./shared_people";
import { knownTurn, useSharedStore } from "./shared_store";
import { useJoining } from "./use_joining";
import { useSharedChat } from "./use_shared_chat";

/** Opens the joining steps when the sidebar, or sharing it, asked for them. */
function useAskedToJoin(workspaceId: string, act: (action: SharedAction) => void) {
  const asked = useSharedDialogs(
    (state) => state.act?.action === "join" && state.act.workspaceId === workspaceId,
  );
  useEffect(() => {
    if (!asked) return;
    useSharedDialogs.setState({ act: null });
    act("join");
  }, [act, asked]);
}

/** A workspace that a whole Space works in: its chats, one turn at a time, on everyone's own computer. */
export function SharedWorkspaceView({
  account,
  userId,
  scope,
  tabId,
  space,
  workspace,
  chatId,
}: {
  account: string;
  userId: string;
  scope: string;
  tabId: string;
  space: Space;
  workspace: SharedWorkspace;
  chatId: string | undefined;
}) {
  const [action, setAction] = useState<SharedAction | null>(null);
  const joining = useJoining(account, userId, workspace);
  const people = useSpacePeople(space.id);
  const { currentDeviceId: deviceId } = joining;
  const shared = useSharedChat({ workspace, chatId, userId, deviceId, people });
  const { chat, chats, conversation, queue, working } = shared;
  const me = memberOf(workspace, userId);
  const archived = Boolean(workspace.archived_at);
  const ready = Boolean(me?.ready) && !archived;
  const running = queue.find((turn) => turn.state === "running");
  const runningHere = running?.user_id === userId && running.device_id === deviceId;
  const path = (!archived && joining.here?.folder) || undefined;
  const agentName = engineDisplayName(workspace.engine_id);
  const conversationId = shared.chatKey;
  const stopped = useSharedStore((state) =>
    knownTurn(state, workspace.id, workspace.stopped_by_turn),
  );
  const activityOpen = useSidePanel((state) => state.activity);
  const sideShown = useSidePanel(sidePanelShown);
  useAskedToJoin(workspace.id, setAction);

  const profile = useMemo(
    () =>
      workspaceAgentProfile(`shared-${workspace.id}`, agentName, {
        account,
        engine: workspace.engine_id,
        spaceId: space.id,
      }),
    [account, agentName, space.id, workspace.engine_id, workspace.id],
  );
  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: true,
    conversationId,
    conversation,
    working,
    hasOlder: shared.hasOlder,
    loadOlder: shared.loadOlder,
  });

  const actions: ActionBarItem[] = [
    {
      id: "activity",
      icon: chatToolInfo.activity.icon,
      label: chatToolInfo.activity.name,
      priority: 4,
      pressed: activityOpen,
      onSelect: () => useSidePanel.getState().toggleActivity(),
    },
  ];
  if (!sideShown || activityOpen)
    actions.push({
      id: "tools",
      icon: Wrench,
      label: "Toolkit",
      priority: 3,
      pressed: false,
      onSelect: () => useSidePanel.getState().togglePanel(),
    });

  const header = (
    <ChannelHeader
      name={workspace.name}
      navigation={
        chats.length ? (
          <TabStrip
            inline
            label={`${workspace.name} chats`}
            tabs={chats.map((item) => ({ id: item.id, label: item.title || "Chat" }))}
            active={chat?.id ?? null}
            onSelect={shared.pick}
            after={
              ready ? (
                <IconButton label="New chat" onClick={shared.newChat}>
                  <Plus />
                </IconButton>
              ) : undefined
            }
          />
        ) : undefined
      }
      actionsLabel="Workspace tools"
      actions={actions}
      end={
        <>
          <OnlineFaces workspace={workspace} />
          <DropdownMenu>
            <MenuTrigger iconOnly icon={MoreHorizontal} label="Workspace actions" />
            <DropdownMenuContent align="end">
              <SharedWorkspaceMenu
                workspace={workspace}
                space={space}
                userId={userId}
                onAct={setAction}
              />
            </DropdownMenuContent>
          </DropdownMenu>
        </>
      }
    />
  );

  const problem = shared.problem || shared.turnsProblem;
  const emptyContent =
    shared.loading && problem ? (
      <ErrorState
        title="Couldn’t load this conversation"
        line={problem}
        action={{ label: "Try again", onClick: shared.retry }}
      />
    ) : shared.loading ? (
      <PaneLoading label="Loading conversation" />
    ) : (
      <div className="px-4">
        <ChannelWelcome
          mark={<AgentAvatar agent={profile} size="lg" />}
          title={workspace.name}
          line={`Everyone in ${space.name} can read this. Messages run one after another, each on its sender’s own computer.`}
        />
      </div>
    );

  const composerRef = useRef<HTMLTextAreaElement | null>(null);
  const replyTo = (quote: string) => {
    replyInChat([scope, "shared", conversationId], quote);
    composerRef.current?.focus();
  };
  const editAgain = (text: string) => {
    appendSessionDraft(scope, "shared", conversationId, text);
    requestAnimationFrame(() => composerRef.current?.focus());
  };
  const sendAgain = async (text: string) => {
    if (!ready || (await shared.send(text)) === "not_ready") setAction("join");
  };
  const stoppedTurn = () => {
    if (!stopped) return "";
    const whose = stopped.user_id === userId ? "your" : `${people.nameOf(stopped.user_id)}’s`;
    const where = chats.find((item) => item.id === stopped.chat_id && item.id !== chat?.id);
    return `It was ${whose} turn${where ? ` in “${where.title}”` : ""}.`;
  };
  const bottom = archived ? (
    <ReadOnlyBar
      line="This workspace is archived. You can read it."
      action={
        mayManage(workspace, userId, space)
          ? {
              label: "Restore",
              onClick: () => void changeSharedWorkspace(workspace, { archived: false }),
            }
          : undefined
      }
    />
  ) : me && ready ? (
    <SharedComposer
      key={conversationId}
      scope={scope}
      target={conversationId}
      textareaRef={composerRef}
      agentName={agentName}
      engine={workspace.engine_id}
      me={me}
      deviceId={deviceId}
      queue={queue}
      onSend={shared.send}
      onNotReady={() => setAction("join")}
    />
  ) : (
    <ReadOnlyBar
      line={
        me
          ? "Finish joining to send messages. You can read along until then."
          : "Join to send messages. You can read along until then."
      }
      action={{ label: me ? "Continue" : "Join", onClick: () => setAction("join") }}
    />
  );

  return (
    <SharedWorkspaceTools
      account={account}
      scope={scope}
      tabId={tabId}
      workspace={workspace}
      path={path}
      readOnly={!ready}
      running={runningHere}
      onReview={
        ready ? (prompt) => appendSessionDraft(scope, "shared", conversationId, prompt) : null
      }
    >
      <AgentWorkspaceFrame
        agent={profile}
        messages={conversation?.messages}
        conversationId={conversationId}
        channelId={conversationId}
        channelName={workspace.name}
        workingFolder={path}
        activityContent={<SharedActivity workspace={workspace} running={running} />}
        header={header}
      >
        <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]">
          <div
            ref={transcriptRef}
            data-slot="shared-workspace-chat-stream"
            onScroll={showEarlier}
            className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${composerScrollClass}`}
          >
            <div className="flex min-h-full w-full shrink-0 flex-col gap-4">
              <ProjectFolder value={path}>
                <TurnAnswersContext.Provider value={shared.answers}>
                  <AgentConversationTranscript
                    showCreate={false}
                    onCreate={() => {}}
                    onRunPlan={() => {}}
                    onKeepPlanning={() => {}}
                    emptyContent={emptyContent}
                    view={{
                      personal: true,
                      conversation,
                      agent: profile,
                      working,
                      onRetry: (text) => void sendAgain(text),
                      onReply: ready ? replyTo : undefined,
                      onEdit: ready ? editAgain : undefined,
                    }}
                  />
                </TurnAnswersContext.Provider>
              </ProjectFolder>
            </div>
          </div>
          <ComposerDock column>
            {workspace.state === "stopped" && !archived ? (
              <StoppedBar
                workspace={workspace}
                who={stoppedTurn()}
                onShowChanges={
                  path && stopped?.user_id === userId && stopped.device_id === deviceId
                    ? () => useSidePanel.getState().open("changes")
                    : undefined
                }
                onCarryOn={
                  ready
                    ? () => void changeSharedWorkspace(workspace, { state: "active" })
                    : undefined
                }
              />
            ) : null}
            <SharedQueue
              workspace={workspace}
              queue={queue}
              userId={userId}
              deviceId={deviceId}
              waitingForMe={shared.waitingForMe}
              chatId={chat?.id}
              onShowChat={shared.pick}
            />
            {bottom}
          </ComposerDock>
        </div>
      </AgentWorkspaceFrame>
      {action === "join" ? (
        <JoinDialog
          account={account}
          userId={userId}
          workspace={workspace}
          joining={joining}
          onClose={() => setAction(null)}
        />
      ) : action ? (
        <SharedWorkspaceDialog
          key={action}
          action={action}
          account={account}
          userId={userId}
          workspace={workspace}
          onClose={() => setAction(null)}
        />
      ) : null}
    </SharedWorkspaceTools>
  );
}
