import { Archive, Users } from "lucide-react";
import { MenuItem, MenuSeparator, MenuSubmenu, type WorkbenchRow } from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import type { WorkspaceView } from "@/features/app-windows";
import type { Space } from "@/features/spaces";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import { OpenElsewhere } from "@/desktop/shell/DesktopLayout/build-page/ProjectRow";
import { SharedWorkspaceMenu } from "./SharedWorkspaceMenu";
import { MemberFaces } from "./SharedFaces";
import { useSharedDialogs, type SharedAction } from "./sharedActions";
import { sharedRouteOf, sharedWorkspacePath } from "./sharedRoute";
import { useSharedStore } from "./sharedStore";
import { useSharedWaitingIds } from "./sharedWaiting";
import { useSharedWorkspaces } from "./useSharedWorkspaces";

type Open = (view: WorkspaceView) => void;

/** The shared workspaces of a Space as rows among the private ones, with who is in each. */
export function useSharedRows(
  space: Space | null | undefined,
  currentRoute: string | undefined,
  onOpen: Open,
): { rows: WorkbenchRow[]; active: SharedWorkspace[]; archived: SharedWorkspace[] } {
  const { workspaces } = useSharedWorkspaces(space?.id);
  const userId = useAuth().user?.id ?? "";
  const queues = useSharedStore((state) => state.queue);
  const shown = sharedRouteOf(currentRoute)?.workspaceId;
  const waiting = useSharedWaitingIds((state) => state.ids);

  const act = (workspace: SharedWorkspace, route: string) => (action: SharedAction) => {
    // Joining shows what the workspace is while its steps are done.
    if (action === "join") openWorkPage(route, onOpen);
    useSharedDialogs.setState({ act: { workspaceId: workspace.id, action } });
  };
  const rowOf = (workspace: SharedWorkspace): WorkbenchRow => {
    const route = sharedWorkspacePath(workspace.space_id, workspace.id);
    const running =
      Boolean(workspace.running) ||
      Boolean(queues[workspace.id]?.some((turn) => turn.state === "running"));
    return {
      id: `shared:${workspace.id}`,
      title: workspace.name,
      detail: "shared",
      keywords: `shared ${workspace.branch} ${workspace.repo_url}`,
      icon: <Users />,
      current: shown === workspace.id,
      statusDot:
        workspace.state === "stopped" || waiting.has(workspace.id)
          ? "waiting"
          : running
            ? "running"
            : undefined,
      trailingBadge: <MemberFaces workspace={workspace} />,
      onOpen: () => openWorkPage(route, onOpen),
      actions: () => (
        <>
          <OpenElsewhere route={route} onOpen={onOpen} />
          <MenuSeparator />
          <SharedWorkspaceMenu
            workspace={workspace}
            space={space}
            userId={userId}
            onAct={act(workspace, route)}
          />
        </>
      ),
    };
  };
  const active = workspaces.filter((item) => !item.archived_at);
  return {
    rows: active.map(rowOf),
    active,
    archived: workspaces.filter((item) => item.archived_at),
  };
}

/** Archived shared workspaces, which stay readable. */
export function ArchivedSharedMenu({
  archived,
  onOpen,
}: {
  archived: readonly SharedWorkspace[];
  onOpen: Open;
}) {
  if (!archived.length) return null;
  return (
    <MenuSubmenu label="Archived shared workspaces" icon={Archive}>
      {archived.map((item) => (
        <MenuItem
          key={item.id}
          label={item.name}
          onSelect={() => openWorkPage(sharedWorkspacePath(item.space_id, item.id), onOpen)}
        />
      ))}
    </MenuSubmenu>
  );
}
