import { EmptyState, ToolSuspense } from "@misty-ui/desktop";
import { useAuth } from "@/features/account";
import { projectRepositoryPort } from "@/features/spaces/code-review/projectPorts";
import { useProjectRepositoryStore } from "@/features/spaces/code-review/projectRepositoryStore";
import { ProjectRepositorySurface } from "@/features/spaces/code-review/ProjectRepositorySurface";
import type { SpaceName } from "./TeamOptions";
import type { StartRepositoryWorkspace } from "@/features/spaces/code-review/ProjectRepositoryViews";
import type { SpaceTeam } from "@misty/work/tasks/taskTypes";

/** The issues or the pull requests of every team with a repository. */
export function TeamsInbox({
  spaces,
  teams,
  source,
  startRepositoryWorkspace,
  onTeam,
  onOpenSettings,
  onTaskCreated,
}: {
  spaces: readonly SpaceName[];
  teams: readonly SpaceTeam[];
  source: "issues" | "prs";
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  onTeam(teamId: string): void;
  onOpenSettings(teamId: string): void;
  onTaskCreated(taskId: string, spaceId: string): void;
}) {
  const { user } = useAuth();
  const owns = useProjectRepositoryStore((state) => state.owns);
  const folders = useProjectRepositoryStore((state) => state.byProjectId);
  // The linked folders on this computer are kept for the Space the window has open.
  const space = spaces.find(({ id }) => owns(user?.id ?? "", id)) ?? spaces[0];
  const linked = teams.filter(
    (team) => team.space_id === space?.id && (team.repository_url || folders[team.id]),
  );
  const Inbox = projectRepositoryPort.maybe()?.Inbox;
  if (!Inbox || !space || !linked.length)
    return (
      <EmptyState
        title={source === "prs" ? "No pull requests" : "No issues"}
        explain
        line="Link a repository to a team to see what is open in it."
      />
    );
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col p-4">
      <ToolSuspense label="Loading the repositories" what="the repositories">
        <Inbox
          spaceId={space.id}
          teams={linked}
          source={source}
          refresh={0}
          onTeam={onTeam}
          renderDetail={(team, item) => (
            <ProjectRepositorySurface
              spaceId={team.space_id}
              team={team}
              surface={source}
              initialItem={item}
              startRepositoryWorkspace={startRepositoryWorkspace}
              onOpenSettings={() => onOpenSettings(team.id)}
              onTaskCreated={(taskId) => onTaskCreated(taskId, team.space_id)}
            />
          )}
        />
      </ToolSuspense>
    </div>
  );
}
