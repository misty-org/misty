import type { ReactNode } from "react";
import { Hammer, Settings2 } from "lucide-react";
import { ChoiceGroup, MenuItem, SidewaysScroll } from "@misty-ui/desktop";
import { useProjectCheckout } from "@/features/spaces/code-review/projectRepositoryStore";
import { ProjectRepositorySurface } from "@/features/spaces/code-review/ProjectRepositorySurface";
import type { StartRepositoryWorkspace } from "@/features/spaces/code-review/ProjectRepositoryViews";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { TeamsInbox } from "@/features/spaces/tasks/TeamsInbox";
import type { TasksPageState, TasksSurface } from "@/features/spaces/tasks/useTasksPageState";
import { PlaceBar, PlaceFrame } from "./PlaceFrame";

const surfaces: readonly { value: TasksSurface; label: string }[] = [
  { value: "prs", label: "Pull requests" },
  { value: "issues", label: "Issues" },
];

/**
 * What a team's repository has open for review, or every team's. Its files, changes and commits are
 * in Build.
 */
export function RepositoryPage({
  s,
  lead,
  onOpenInBuild,
  startRepositoryWorkspace,
  onTaskCreated,
}: {
  s: TasksPageState;
  lead?: ReactNode;
  /** Opens a checkout's changes and commits. */
  onOpenInBuild?(checkout: string): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  onTaskCreated(taskId: string, spaceId?: string): void;
}) {
  const { team, teams, wanted, setWanted, go } = s;
  const settingsFor = (id: string) => go({ kind: "settings", id });
  const checkout = useProjectCheckout(team?.id);
  return (
    <PlaceFrame
      label={team ? "Repository" : "Reviews"}
      fill
      toolbar={[
        <TasksHeader
          key="header"
          s={s}
          lead={lead}
          menu={
            team ? (
              <>
                {checkout && onOpenInBuild ? (
                  <MenuItem
                    icon={Hammer}
                    label="Changes and commits in Build"
                    onSelect={() => onOpenInBuild(checkout)}
                  />
                ) : null}
                <MenuItem
                  icon={Settings2}
                  label="Team settings"
                  onSelect={() => settingsFor(team.id)}
                />
              </>
            ) : undefined
          }
        />,
        <PlaceBar
          key="tools"
          start={
            <SidewaysScroll fade>
              <ChoiceGroup label="Shows" value={wanted} onChange={setWanted} options={surfaces} />
            </SidewaysScroll>
          }
        />,
      ]}
    >
      {team ? (
        <ProjectRepositorySurface
          spaceId={team.space_id}
          team={team}
          surface={wanted}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onOpenSettings={() => settingsFor(team.id)}
          onTaskCreated={(taskId) => onTaskCreated(taskId, team.space_id)}
        />
      ) : (
        <TeamsInbox
          spaces={s.spaces}
          teams={teams}
          source={wanted}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onTeam={(id) => go({ kind: "team", id })}
          onOpenSettings={settingsFor}
          onTaskCreated={onTaskCreated}
        />
      )}
    </PlaceFrame>
  );
}
