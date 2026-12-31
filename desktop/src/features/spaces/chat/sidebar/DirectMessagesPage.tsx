import { Navigate } from "react-router-dom";
import { MessagesSquare } from "lucide-react";
import { EmptyState, ErrorState, PaneLoading } from "@misty-ui/desktop";
import { conversationPath } from "@/features/spaces/chat/chatRoute";
import { useSpaceConversationList } from "@/features/spaces/chat/spaceConversationsResource";
import { useDirectConversations } from "./directConversations";

/** Opens the latest direct message in a Space. */
export function DirectMessagesPage({ spaceId }: { spaceId: string }) {
  const list = useSpaceConversationList(spaceId);
  const direct = useDirectConversations(list.data);
  if (list.error && !direct)
    return (
      <ErrorState
        title="Couldn’t load direct messages"
        action={{ label: "Try again", onClick: () => void list.reload() }}
      />
    );
  if (spaceId && !direct) return <PaneLoading label="Loading messages" />;
  if (direct?.[0]) return <Navigate to={conversationPath(spaceId, direct[0])} replace />;
  return (
    <EmptyState
      icon={MessagesSquare}
      title="No direct messages yet"
      line="Start a direct message with someone in your Space."
    />
  );
}
