import { useNavigate } from "react-router-dom";

import { EmptyState, ErrorState, PaneLoading } from "@misty/ui";
import { useAuth } from "@/features/account";
import { useWorkspaceViewFocused, type WorkspaceView } from "@/features/app-windows";
import { libraryShareId } from "@/shared/lib/library_share_route";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { directName, useAccountDirectory, refreshDirectory } from "@/features/spaces/messages";
import { DirectConversation, MyLibrary, People } from "@/features/spaces/personal";
import { MyAgents } from "./MyAgents";
import { directMessagePath, useStartConversation } from "./use_start_conversation";

export default function PersonalHome({ tab }: { tab: WorkspaceView }) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const directory = useAccountDirectory(me);
  const path = tab.route.split(/[?#]/)[0];
  const conversation = directory.conversations?.find((dm) => path === directMessagePath(dm.id));
  const name = conversation
    ? directName(conversation, me)
    : path === "/home/friends"
      ? "Friends"
      : path === "/home/library"
        ? "My Library"
        : path === "/home/agents"
          ? "Agents"
          : "Friends";
  useWorkspaceViewTitleSafe(tab.id, name);
  const focused = useWorkspaceViewFocused();
  const navigate = useNavigate();
  if (!me || !directory.owner) return <PaneLoading label="Opening Home" />;
  if (path === "/home/library") {
    const share = libraryShareId(tab.route);
    return <MyLibrary key={JSON.stringify([directory.owner, share])} initialGrant={share} />;
  }
  if (path === "/home/agents") return <MyAgents key={directory.owner} />;
  if (directory.error)
    return (
      <ErrorState
        title="Couldn’t load friends and messages"
        action={{ label: "Try again", onClick: () => void refreshDirectory() }}
      />
    );
  if (!directory.friends || !directory.conversations)
    return <PaneLoading label="Loading messages" />;
  if (conversation)
    return (
      <div className="flex h-full min-h-0 flex-col">
        <DirectConversation
          key={directory.owner + ":" + conversation.id}
          dm={conversation}
          me={me}
          friends={directory.friends.friends}
          focused={focused}
          close={() => navigate("/home/friends")}
        />
      </div>
    );
  if (path.startsWith("/home/messages/"))
    return (
      <EmptyState
        title="This conversation is unavailable"
        action={{ label: "Friends", onClick: () => navigate("/home/friends") }}
      />
    );
  return <FriendsPage key={directory.owner} me={me} />;
}

function FriendsPage({ me }: { me: string }) {
  const { friends, owner } = useAccountDirectory(me);
  const navigate = useNavigate();
  const { busy, create } = useStartConversation(owner, (path) => navigate(path));
  if (!friends) return null;
  return <People friends={friends} pending={busy} create={create} />;
}
