import { Users } from "lucide-react";
import { EmptyState, ErrorState, PaneLoading } from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspaceTitlePort";
import { SharedWorkspaceView } from "./SharedWorkspaceView";
import type { SharedRoute } from "./sharedRoute";
import { useSharedWorkspaces } from "./useSharedWorkspaces";

/** The page of one shared workspace. Only people who are in its Space can open it. */
export function SharedWorkspaceHome({
  route,
  account,
  scope,
  tabId,
}: {
  route: SharedRoute;
  account: string;
  scope: string;
  tabId: string;
}) {
  const userId = useAuth().user?.id ?? "";
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === route.spaceId));
  const { workspaces, loaded, error, reload } = useSharedWorkspaces(space?.id);
  const workspace = workspaces.find((item) => item.id === route.workspaceId);
  useWorkspaceViewTitleSafe(tabId, workspace?.name ?? "Work");
  if (space && workspace)
    return (
      <SharedWorkspaceView
        key={workspace.id}
        account={account}
        userId={userId}
        scope={scope}
        tabId={tabId}
        space={space}
        workspace={workspace}
        chatId={route.chatId}
      />
    );
  if (space && error && !loaded)
    return (
      <ErrorState
        title="Couldn’t open this workspace"
        line={errorText(error)}
        action={{ label: "Try again", onClick: () => void reload() }}
      />
    );
  if (space && !loaded) return <PaneLoading label="Opening the workspace" />;
  return (
    <EmptyState
      explain
      icon={Users}
      title="This workspace isn’t available"
      line="It was removed, or you aren’t in its Space anymore."
    />
  );
}
