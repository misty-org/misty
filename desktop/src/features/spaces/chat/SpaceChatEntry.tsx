import { useEffect, useMemo } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Phone } from "lucide-react";
import { Button, notify, Surface, Text, ToolSuspense } from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { useVoicePresence, watchVoicePresence } from "@/features/spaces/list/voicePresence";
import { spacesAPI } from "@/features/spaces/api/api";
import { useSignedInUserId } from "@/shared/lib/signedInAccount";
import { useCallStore } from "@misty/work/calls/callStore";
import { joinVoiceChannel } from "@misty/work/calls/voiceChannels";
import { noteOutgoingCallRing } from "@/shared/lib/callRingState";
import { callStageView } from "@/features/spaces/callsPort";
import { useChatBar } from "./components/ChatBarButtons";
import { ConversationLoadState, ConversationUnavailable } from "./components/ConversationStates";
import { conversationPath, spaceChatPath } from "./chatRoute";
import { useSpaceConversationList } from "./spaceConversationsResource";
import { useSpaceThreads } from "./sidebar/useSpaceThreads";
import { chatMuteId } from "@/shared/lib/messageNotices";
import { loadSpaceMembers } from "./loadSpaceMembers";
import { SpaceChat } from "./SpaceChat";
import { ForumChannelView } from "./components/ForumChannelView";
import { useDirectChat } from "./components/DirectChat";
import { ChatPanelScope } from "./ChatPanelScope";
import { useScopedChatPanel } from "./chatSidePanelStore";

type EntryProps = React.ComponentProps<typeof SpaceChat> & { assistantChannel?: string };

export function SpaceChatEntry(props: EntryProps) {
  const [params] = useSearchParams();
  const conversationId =
    props.assistantChannel ?? props.conversationId ?? params.get("conversation") ?? "";
  return (
    <ChatPanelScope spaceId={props.spaceId} conversationId={conversationId}>
      <Conversation {...props} conversationId={conversationId} />
    </ChatPanelScope>
  );
}

function Conversation({ assistantChannel, ...props }: EntryProps & { conversationId: string }) {
  const { spaceId } = props;
  const conversationId = assistantChannel ?? props.conversationId;
  const navigate = useNavigate();
  const userId = useSignedInUserId();
  const [params, setParams] = useSearchParams();
  const listed = useSpaceConversationList(conversationId ? spaceId : "");
  const openConversation = conversationId
    ? listed.data?.find((item) => item.id === conversationId)
    : undefined;
  const members = useSpacesStore((s) => s.membersBySpace[spaceId]);
  useEffect(() => {
    if (!members) void loadSpaceMembers(spaceId).catch(() => {});
  }, [members, spaceId]);
  useEffect(() => watchVoicePresence(spaceId), [spaceId]);
  const direct = useDirectChat(spaceId, openConversation);
  const spaceThreads = useSpaceThreads(spaceId);
  const channelThreads = useMemo(
    () =>
      spaceThreads
        .filter((thread) => (thread.root.conversation_id ?? "") === conversationId)
        .sort((a, b) => b.last_reply_at.localeCompare(a.last_reply_at)),
    [spaceThreads, conversationId],
  );
  const activeCall = useCallStore((state) => state.active);
  const inThisCall = Boolean(
    conversationId &&
    activeCall?.place.spaceId === spaceId &&
    activeCall?.place.channelId === conversationId,
  );
  const voicePresence = useVoicePresence((state) =>
    conversationId ? state.bySpace[spaceId]?.[conversationId] : undefined,
  );
  const voiceParticipants = voicePresence ?? [];
  const threadRootId = useScopedChatPanel((state) => state.threadRootId);
  const threadsListOpen = useScopedChatPanel((state) => state.threadsListOpen);
  const openThreadsList = useScopedChatPanel((state) => state.openThreadsList);
  const closeThreadsList = useScopedChatPanel((state) => state.closeThreadsList);
  const closeThread = useScopedChatPanel((state) => state.closeThread);
  const threadUnread = channelThreads.reduce((sum, thread) => sum + thread.unread_count, 0);

  const canCall = Boolean(
    openConversation &&
    userId &&
    openConversation.kind !== "forum" &&
    !openConversation.archived_at &&
    (!direct || !direct.readOnly) &&
    (openConversation.permissions?.includes("voice.connect") ?? true),
  );
  const startCall = (video: boolean) => {
    if (!openConversation || !userId) return;
    const label = direct?.name ?? openConversation.title;
    const chatPath = conversationPath(spaceId, openConversation);
    void joinVoiceChannel(
      { spaceId, channelId: openConversation.id, name: label, chatPath },
      userId,
      { video },
    )
      .then(() => {
        if (direct && voiceParticipants.length === 0) {
          return spacesAPI
            .startCallRing(spaceId, openConversation.id, video)
            .then((res) => noteOutgoingCallRing(spaceId, openConversation.id, res.ring_id))
            .catch(() => undefined);
        }
      })
      .catch((error) =>
        notify({
          message: error instanceof Error ? error.message : "Could not start the call.",
          tone: "error",
        }),
      );
  };

  const bar = useChatBar({
    spaceId,
    conversationId,
    muteId: chatMuteId(spaceId, conversationId),
    calls:
      openConversation && (direct || openConversation.kind === "text")
        ? {
            disabled: !canCall || inThisCall,
            videoDisabled: !(openConversation.permissions?.includes("voice.video") ?? true),
            start: startCall,
          }
        : undefined,
    threads: !direct
      ? {
          unread: threadUnread,
          open: threadsListOpen || Boolean(threadRootId),
          toggle: () => {
            if (threadsListOpen) {
              closeThreadsList();
            } else if (threadRootId) {
              closeThread();
              if (params.has("thread")) {
                const next = new URLSearchParams(params);
                next.delete("thread");
                setParams(next, { replace: true });
              }
              openThreadsList();
            } else {
              openThreadsList();
            }
          },
        }
      : undefined,
  });
  const backToChat = () => navigate(spaceChatPath(spaceId), { replace: true });
  if (conversationId && !listed.data)
    return (
      <ConversationLoadState
        error={listed.error ? "Check your connection and try again." : ""}
        onRetry={() => void listed.reload()}
      />
    );
  if (
    conversationId &&
    (!openConversation ||
      openConversation.space_id !== spaceId ||
      openConversation.readable === false)
  )
    return <ConversationUnavailable onBack={backToChat} />;
  if (openConversation?.kind === "forum") {
    return (
      <ForumChannelView
        spaceId={spaceId}
        conversation={openConversation}
        workspaceTabId={props.workspaceTabId}
        actions={bar.actions}
        search={bar.search}
        start={props.start}
        autoSaveId={props.autoSaveId}
      />
    );
  }
  const StageComponent = inThisCall ? callStageView.maybe() : undefined;
  const activeStage =
    inThisCall && StageComponent ? (
      <ToolSuspense label="Opening the call" what="the call">
        <StageComponent />
      </ToolSuspense>
    ) : undefined;
  const joinBanner =
    !inThisCall && voiceParticipants.length > 0 && canCall ? (
      <Surface
        tone="card"
        radius="md"
        className="mx-4 mt-2 flex items-center justify-between gap-2 px-3 py-2"
      >
        <div className="flex min-w-0 items-center gap-2">
          <Phone aria-hidden="true" />
          <Text size="meta" weight="medium" tone="bright">
            {`Call in progress (${voiceParticipants.length} ${voiceParticipants.length === 1 ? "person" : "people"})`}
          </Text>
        </div>
        <Button type="button" size="sm" variant="primary" onClick={() => startCall(false)}>
          Join call
        </Button>
      </Surface>
    ) : null;
  const enhancedDm = direct
    ? {
        ...direct,
        notice: joinBanner,
      }
    : undefined;
  return (
    <SpaceChat
      {...props}
      dm={enhancedDm}
      callBanner={!direct ? joinBanner : undefined}
      onStartCall={canCall && !inThisCall ? () => startCall(false) : undefined}
      stage={activeStage ?? props.stage}
      actions={bar.actions}
      search={bar.search}
    />
  );
}
