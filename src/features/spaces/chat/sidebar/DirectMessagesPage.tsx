import { useMemo } from "react";
import { Navigate, useLocation, useNavigate } from "react-router-dom";
import { MessagesSquare } from "lucide-react";
import { EmptyState, ErrorState, PaneLoading, useHideTabBar, useStack } from "@misty/ui";
import { useAuth } from "@/features/account";

import { useSpacesStore } from "@/features/spaces";
import {
  directName,
  refreshDirectory,
  useAccountDirectory,
  type SocialPerson,
} from "@/features/spaces/messages";
import { DirectConversation } from "../../messages/DirectConversation";

import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { directMessagePath } from "./use_start_conversation";

export default function DirectMessagesPage({
  route,
  tabId,
  focused,
}: {
  route: string;
  tabId?: string;
  focused?: boolean;
}) {
  const stack = useStack();
  const location = useLocation();
  useHideTabBar(Boolean(stack));
  const { user } = useAuth();
  const me = user?.id ?? "";
  const directory = useAccountDirectory(me);
  const membersBySpace = useSpacesStore((s) => s.membersBySpace);
  const path = route.split(/[?#]/)[0] ?? "";
  const conversation = directory.conversations?.find((dm) => path === directMessagePath(dm.id));
  const name = conversation ? directName(conversation, me) : "Direct Messages";
  useWorkspaceViewTitleSafe(tabId, name);
  const navigate = useNavigate();
  const close = () => (stack ? stack.pop() : navigate("/chats"));

  const people = useMemo<SocialPerson[]>(() => {
    const byId = new Map<string, SocialPerson>();
    for (const list of Object.values(membersBySpace)) {
      for (const member of list ?? []) {
        if (!member.user_id || member.user_id === me || byId.has(member.user_id)) continue;
        byId.set(member.user_id, {
          user_id: member.user_id,
          username: member.name || member.email || member.user_id,
          avatar_version: member.avatar_version ?? 0,
        });
      }
    }
    for (const dm of directory.conversations ?? []) {
      for (const peer of dm.members) {
        if (!peer.user_id || peer.user_id === me || byId.has(peer.user_id)) continue;
        byId.set(peer.user_id, peer);
      }
    }
    return [...byId.values()];
  }, [directory.conversations, me, membersBySpace]);

  if (!me || !directory.owner) return <PaneLoading label="Opening Direct Messages" />;
  if (directory.error) {
    return (
      <ErrorState
        title="Couldn’t load direct messages"
        action={{ label: "Try again", onClick: () => void refreshDirectory() }}
      />
    );
  }
  if (!directory.conversations) return <PaneLoading label="Loading messages" />;
  if (conversation) {
    return (
      <div className="flex h-full min-h-0 flex-col">
        <DirectConversation
          key={directory.owner + ":" + conversation.id}
          dm={conversation}
          me={me}
          people={people}
          focused={focused ?? location.pathname === path}
          close={close}
        />
      </div>
    );
  }
  if (path.startsWith("/chats/")) {
    return (
      <EmptyState
        icon={MessagesSquare}
        title="This conversation is unavailable"
        action={{ label: "Direct Messages", onClick: close }}
      />
    );
  }
  if (directory.conversations.length > 0) {
    return <Navigate to={directMessagePath(directory.conversations[0]!.id)} replace />;
  }
  return (
    <EmptyState
      icon={MessagesSquare}
      title="No direct messages yet"
      line="Start a direct message with someone in your Space."
    />
  );
}
