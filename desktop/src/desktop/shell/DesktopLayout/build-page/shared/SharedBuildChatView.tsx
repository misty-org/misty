import { useEffect, useMemo, useRef, useState } from "react";
import { Eye, GitFork } from "lucide-react";
import {
  Badge,
  Button,
  ChannelHeader,
  EmptyState,
  ErrorState,
  PaneLoading,
  Text,
  composerScrollClass,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  AgentConversationTranscript,
  TurnAnswersContext,
  baseTurnItems,
  seedTurnItems,
  type TurnAnswers,
} from "@/features/agents/transcript";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import {
  sharedBuildTurnsAsSharedTurns,
  type SharedBuildChatSummary,
} from "@misty/work/spaces/shared_build_chats";
import { withSenders } from "@misty/work/spaces/shared_build_work";
import type { SharedChat, SharedTurn, SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { CloseSplit } from "@/desktop/shell/DesktopLayout/build-page/CloseSplit";
import { useTranscriptScroll } from "@/desktop/shell/DesktopLayout/build-page/workspaces/use_transcript_scroll";
import { workspaceAgentProfile } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_agent_profile";
import { SharedChatCopyDialog } from "./SharedChatCopyDialog";
import { useOpenSharedBuildChat } from "./shared_build_chat_store";
import { SharedBuildComposer } from "./SharedBuildComposer";
import { SharedBuildFaces, SharedBuildHistory, SharedBuildPreviews } from "./SharedBuildTogether";
import { useSharedBuildTogether } from "./shared_build_work_store";
import { sharedConversation, type SharedTurnView } from "./shared_transcript";

const readOnlyAnswers: TurnAnswers = {
  mayAnswer: () => false,
  mayAnswerQuestion: () => false,
  maySkipQuestion: () => false,
  notesInComposer: false,
  answer: () => Promise.reject(new Error("This shared chat is view only.")),
  answerQuestion: () => Promise.reject(new Error("This shared chat is view only.")),
  decidePlan: () => Promise.reject(new Error("This shared chat is view only.")),
};

function useSeedViewerItems(views: readonly SharedTurnView[]) {
  const placed = useRef(new Map<string, SharedTurn>());
  useEffect(() => {
    for (const { runId, items, live, turn } of views) {
      if (!items.length || placed.current.get(runId) === turn) continue;
      placed.current.set(runId, turn);
      if (live) baseTurnItems(runId, items);
      else seedTurnItems(runId, items);
    }
  }, [views]);
}

function syntheticWorkspaceForCopy(chat: SharedBuildChatSummary): SharedWorkspace {
  return {
    id: chat.session_id,
    space_id: chat.space_id,
    name: chat.title || "Shared Build chat",
    repo_url: "",
    base_branch: "",
    branch: "",
    setup: [],
    setup_version: 0,
    engine_id: chat.engine_id || "claude",
    created_by: chat.owner_user_id,
    state: "active",
    stop_reason: "",
    stopped_by_turn: "",
    created_at: chat.shared_at,
    members: [],
    online: [],
  };
}

/**
 * A Build chat someone shared with the signed-in person. Who may only read has no composer and no control over the
 * owner's agent. Who may work in it can write, steer, stop and approve commands inside the chat's own computer. Nobody
 * here gets the owner's folder, terminal or browser.
 */
export function SharedBuildChatView({
  sessionId,
  account,
  scope,
  tabId,
}: {
  sessionId: string;
  account: string;
  scope: string;
  tabId: string;
}) {
  const userId = useAuth().user?.id ?? "";
  const { data, revoked, problem, reload, loadOlder } = useOpenSharedBuildChat(account, sessionId);
  const [copyOpen, setCopyOpen] = useState(false);

  const chat = data?.chat;
  const { together, typed, act } = useSharedBuildTogether(account, sessionId, {
    enabled: Boolean(chat) && !revoked,
    present: true,
  });
  const works = (together?.level ?? chat?.level) === "work";
  useWorkspaceViewTitleSafe(tabId, chat?.title ?? "Shared chat");

  const sharedTurns = useMemo(
    () =>
      chat && data
        ? withSenders(sharedBuildTurnsAsSharedTurns(chat, data.turns), together?.actions ?? [])
        : [],
    [chat, data, together?.actions],
  );
  const viewerPeople = useMemo(() => {
    const person = (uid: string) => together?.people.find((item) => item.user_id === uid);
    return {
      nameOf: (uid: string) =>
        chat && uid === chat.owner_user_id ? chat.owner_name : (person(uid)?.name ?? "Someone"),
      avatarOf: (uid: string) =>
        chat && uid === chat.owner_user_id
          ? chat.owner_avatar_version
          : (person(uid)?.avatar_version ?? 0),
    };
  }, [chat, together?.people]);
  const viewer = useMemo(() => ({ id: userId, ...viewerPeople }), [userId, viewerPeople]);
  const syntheticChat = useMemo<SharedChat | undefined>(
    () =>
      chat
        ? {
            id: chat.session_id,
            title: chat.title,
            created_by: chat.owner_user_id,
            created_at: chat.shared_at,
          }
        : undefined,
    [chat],
  );
  const { views, conversation } = useMemo(
    () =>
      syntheticChat
        ? sharedConversation(syntheticChat, sharedTurns, viewer)
        : { views: [] as SharedTurnView[], conversation: undefined },
    [sharedTurns, syntheticChat, viewer],
  );
  useSeedViewerItems(views);
  const known = useMemo(() => new Set(views.map((view) => view.runId)), [views]);

  const working = views.some((v) => v.live);
  const agentName = engineDisplayName(chat?.engine_id || "claude");
  const profile = useMemo(
    () =>
      workspaceAgentProfile(`shared-build-${sessionId}`, agentName, {
        account,
        engine: chat?.engine_id || "claude",
        spaceId: chat?.space_id,
      }),
    [account, agentName, chat?.engine_id, chat?.space_id, sessionId],
  );

  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: true,
    conversationId: sessionId,
    conversation,
    working,
    hasOlder: Boolean(data?.hasMore),
    loadOlder,
  });

  if (revoked) {
    return (
      <div className="flex h-full min-h-0 flex-1 flex-col bg-pane">
        <ChannelHeader name="Shared chat" end={<CloseSplit tabId={tabId} />} />
        <EmptyState
          explain
          icon={Eye}
          title="Sharing has ended"
          line="The owner stopped sharing this chat, deleted it, or one of you left the Space. Any copy you already made stays in your own Build threads."
        />
      </div>
    );
  }

  if (!data && problem) {
    return (
      <div className="flex h-full min-h-0 flex-1 flex-col bg-pane">
        <ChannelHeader name="Shared chat" end={<CloseSplit tabId={tabId} />} />
        <ErrorState
          title="Couldn’t open this shared chat"
          line={problem}
          action={{ label: "Try again", onClick: reload }}
        />
      </div>
    );
  }

  if (!data || !chat || !syntheticChat) {
    return (
      <div className="flex h-full min-h-0 flex-1 flex-col bg-pane">
        <ChannelHeader name="Shared chat" end={<CloseSplit tabId={tabId} />} />
        <PaneLoading label="Loading shared chat" />
      </div>
    );
  }

  const provenance = `Copied from ${chat.owner_name}’s shared Build chat “${chat.title}” in ${chat.space_name}. Private continuation — nothing here is shared back.`;

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]">
      <ChannelHeader
        name={chat.title}
        topic={`Shared by ${chat.owner_name} in ${chat.space_name}`}
        end={
          <>
            <SharedBuildFaces together={together} />
            <SharedBuildPreviews together={together} />
            <Badge variant="outline">{works ? "You can work here" : "View only"}</Badge>
            <Button
              size="sm"
              variant={chat.handed ? "primary" : "secondary"}
              icon={GitFork}
              onClick={() => setCopyOpen(true)}
            >
              Copy to my agent
            </Button>
            <CloseSplit tabId={tabId} />
          </>
        }
      />
      <div
        ref={transcriptRef}
        data-slot="shared-build-chat-stream"
        onScroll={showEarlier}
        className={`misty-scrollbar-stable flex min-h-0 min-w-0 flex-1 select-text flex-col overflow-y-auto pt-3 ${works ? composerScrollClass : "pb-8"}`}
      >
        <div className="flex min-h-full w-full shrink-0 flex-col gap-4">
          <div className="mx-auto w-full max-w-3xl px-4">
            <div className="rounded-md border border-edge bg-panel-subtle px-3 py-2">
              <Text size="meta" tone="muted" wrap>
                {chat.handed
                  ? `${chat.owner_name} handed this chat to you. Copy it to your own agent and carry on there. `
                  : ""}
                {works
                  ? `${chat.owner_name} let you work in this chat in ${chat.space_name}. It runs on their computer with their agent account, inside a computer of its own. Everyone in it sees what you write.`
                  : `View-only Build chat shared by ${chat.owner_name} in ${chat.space_name}. Copy it to your own agent to continue privately.`}
              </Text>
            </div>
            <SharedBuildHistory together={together} userId={userId} />
          </div>
          <TurnAnswersContext.Provider value={readOnlyAnswers}>
            <AgentConversationTranscript
              showCreate={false}
              onCreate={() => {}}
              emptyContent={
                <EmptyState
                  icon={Eye}
                  title={chat.title}
                  line={`Shared by ${chat.owner_name}. New messages appear here live while sharing is on.`}
                />
              }
              view={{
                personal: true,
                conversation,
                agent: profile,
                working,
                onRetry: () => {},
              }}
            />
          </TurnAnswersContext.Provider>
        </div>
      </div>
      {works ? (
        <SharedBuildComposer
          scope={scope}
          sessionId={sessionId}
          agentName={agentName}
          ownerName={chat.owner_name}
          userId={userId}
          working={working}
          known={known}
          together={together}
          typed={typed}
          act={act}
        />
      ) : null}
      <SharedChatCopyDialog
        open={copyOpen}
        onOpenChange={setCopyOpen}
        account={account}
        scope={scope}
        userId={userId}
        spaceName={chat.space_name}
        workspace={syntheticWorkspaceForCopy(chat)}
        chat={syntheticChat}
        turns={sharedTurns}
        people={viewerPeople}
        provenance={provenance}
      />
    </div>
  );
}
