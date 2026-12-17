import { useAuth } from "@/features/account";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { EmptyState, ErrorState, FramedPage, lazyTool, ToolSuspense } from "@misty/ui";
import { spaceNavigationName } from "@/features/spaces/routes/space_lifecycle";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { ChatPanelFrame, ChatPanelBar } from "./ChatPanelFrame";
import { ChatPanelScope } from "./ChatPanelScope";
import { ChatMessagesLoading } from "./components/ChatMessagesLoading";
import { ConversationLoadState, ConversationUnavailable } from "./components/ConversationStates";
import { useSpaceConversations } from "./sidebar/use_space_conversations";
import { homeChatSpace, useOpenSpaceChat } from "./use_open_space_chat";

const SpaceChat = lazyTool(async () => {
  const { SpaceChat } = await import("./SpaceChat");
  return { default: SpaceChat };
});
const NoSpaces = lazyTool(async () => {
  const { NoSpaces } = await import("@/features/spaces/create/NoSpaces");
  return { default: NoSpaces };
});

const panelConversations = createDeviceSettingMap<string>({
  scope: "spaces.chat.panel",
  normalize: (stored) => (typeof stored === "string" ? stored : undefined),
});

export function getPanelConversation(spaceId: string) {
  return panelConversations.get(spaceId);
}

function MissingPanelSpace() {
  const ready = useSpacesStore((s) => s.snapshotReady);
  const error = useSpacesStore((s) => s.error);
  const load = useSpacesStore((s) => s.load);
  const hasSpaces = useSpacesStore((s) => s.spaces.length > 0);
  if (error) {
    return (
      <ErrorState
        title="Spaces could not be loaded"
        action={{ label: "Try again", onClick: () => void load({ force: true }) }}
      />
    );
  }
  if (!ready) return <ChatMessagesLoading framed />;
  if (hasSpaces) return <EmptyState title="This Space is unavailable" />;
  return (
    <ToolSuspense label="Loading Spaces" what="Spaces">
      <NoSpaces />
    </ToolSuspense>
  );
}

export function SpaceChatPanel(props: { onClose: () => void }) {
  const space = useSpacesStore((state) => homeChatSpace(state.spaces));
  const { user } = useAuth();
  const openFullChat = useOpenSpaceChat();
  const data = useSpaceConversations(space?.id ?? "");
  const saved = panelConversations.useEntry(space?.id) ?? "";
  const conversations = data.conversations.filter(
    (item) =>
      item.space_id === space?.id &&
      item.kind === "text" &&
      item.readable !== false &&
      !item.archived_at,
  );
  // Do not restore a cached destination before checking the Space's channel
  // list. In particular a revoked channel must not turn into a public draft.
  const conversationId = conversations.some((item) => item.id === saved) ? saved : "";
  const denied = saved && !conversationId && data.conversations.some((item) => item.id === saved);
  const pending = saved && (data.loading || data.error);
  const setConversationId = (id: string) => {
    if (space) panelConversations.set(space.id, id || undefined);
  };
  const bar = (
    <ChatPanelBar
      conversations={conversations}
      currentUserId={user?.id}
      generalName={space?.general_channel_name || "general"}
      selected={conversationId}
      onSelect={setConversationId}
      onOpen={space && !pending && !denied ? () => openFullChat(conversationId) : undefined}
      onClose={props.onClose}
    />
  );
  return (
    <ChatPanelFrame onClose={props.onClose}>
      {!space || pending || denied ? (
        <FramedPage toolbar={bar}>
          {!space ? (
            <MissingPanelSpace />
          ) : denied ? (
            <ConversationUnavailable onBack={() => setConversationId("")} />
          ) : (
            <ConversationLoadState error={data.error} onRetry={data.retry} />
          )}
        </FramedPage>
      ) : (
        <ToolSuspense
          label="Loading the chat"
          what="the chat"
          frame={(state) => <FramedPage toolbar={bar}>{state}</FramedPage>}
        >
          <ChatPanelScope spaceId={space.id} conversationId={conversationId}>
            <SpaceChat
              spaceId={space.id}
              spaceName={spaceNavigationName(space)}
              conversationId={conversationId}
              panel
              header={bar}
              onBack={() => setConversationId("")}
            />
          </ChatPanelScope>
        </ToolSuspense>
      )}
    </ChatPanelFrame>
  );
}
