import { useState } from "react";
import { useNavigate } from "react-router-dom";

import { EmptyState, ErrorState, PaneLoading, notify } from "@misty/ui";
import { useAuth } from "@/features/account";
import { useWorkspaceViewFocused, type WorkspaceView } from "@/features/app-windows";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { DirectConversation } from "@/features/spaces/messages/DirectConversation";
import { People } from "@/features/spaces/messages/Friends";
import { directName, socialAPI } from "@/features/spaces/messages/social_api";
import { useAccountDirectory, refreshDirectory } from "@/features/spaces/messages/social_directory";
import { MyLibrary } from "@/features/spaces/artifacts/MyLibrary";
import { MyAgents } from "./MyAgents";

export default function PersonalHome({ tab }: { tab: WorkspaceView }) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const directory = useAccountDirectory(me);
  const path = tab.route.split(/[?#]/)[0];
  const conversation = directory.conversations?.find(
    (dm) => path === "/home/messages/" + encodeURIComponent(dm.id),
  );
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
  if (path === "/home/library") return <MyLibrary key={directory.owner} />;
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
  const { friends } = useAccountDirectory(me);
  const navigate = useNavigate();
  const [busy, setBusy] = useState(false);
  if (!friends) return null;
  async function create(ids: string[], title: string, confirmed: boolean) {
    if (busy) return;
    setBusy(true);
    try {
      const dm = await socialAPI.create(ids, title, confirmed);
      await refreshDirectory();
      navigate("/home/messages/" + encodeURIComponent(dm.id));
    } catch {
      notify({ message: "Couldn’t open this conversation. Try again.", tone: "error" });
    } finally {
      setBusy(false);
    }
  }
  return <People friends={friends} pending={busy} create={create} />;
}
