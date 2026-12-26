import type { ReactNode } from "react";
import { Settings2 } from "lucide-react";
import { ChoiceGroup, MenuItem, SidewaysScroll } from "@misty/ui";
import { ProjectRepositorySurface } from "@/features/spaces/tasks/ProjectRepositorySurface";
import type { StartRepositoryWorkspace } from "@/features/spaces/tasks/ProjectRepositoryViews";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { TeamsInbox } from "@/features/spaces/tasks/TeamsInbox";
import type { TasksPageState, TasksSurface } from "@/features/spaces/tasks/use_tasks_page_state";
import { PlaceBar, PlaceFrame } from "./PlaceFrame";

const surfaces: readonly { value: TasksSurface; label: string }[] = [
  { value: "prs", label: "Pull requests" },
  { value: "issues", label: "Issues" },
  { value: "diffs", label: "Changes" },
  { value: "commits", label: "Commits" },
];

/** A team's repository, or what every team's repository has open for review. */
export function RepositoryPage({
  s,
  lead,
  onExternalIssues,
  startRepositoryWorkspace,
  onTaskCreated,
}: {
  s: TasksPageState;
  lead?: ReactNode;
  onExternalIssues?(): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  onTaskCreated(taskId: string, spaceId?: string): void;
}) {
  const { team, teams, wanted, setWanted, go } = s;
  const settingsFor = (id: string) => go({ kind: "settings", id });
  // Every team at once has what waits on people, not files.
  const offered = team ? surfaces : surfaces.slice(0, 2);
  const surface = offered.some(({ value }) => value === wanted) ? wanted : "prs";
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
              <MenuItem
                icon={Settings2}
                label="Team settings"
                onSelect={() => settingsFor(team.id)}
              />
            ) : onExternalIssues ? (
              <MenuItem label="Linear and Jira issues" onSelect={onExternalIssues} />
            ) : undefined
          }
        />,
        <PlaceBar
          key="tools"
          start={
            <SidewaysScroll fade>
              <ChoiceGroup
                label="Shows"
                value={surface}
                onChange={setWanted}
                options={[...offered]}
              />
            </SidewaysScroll>
          }
        />,
      ]}
    >
      {team ? (
        <ProjectRepositorySurface
          spaceId={team.space_id}
          team={team}
          surface={surface}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onOpenSettings={() => settingsFor(team.id)}
          onTaskCreated={(taskId) => onTaskCreated(taskId, team.space_id)}
        />
      ) : (
        <TeamsInbox
          spaces={s.spaces}
          teams={teams}
          source={surface === "issues" ? "issues" : "prs"}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onTeam={(id) => go({ kind: "team", id })}
          onOpenSettings={settingsFor}
          onTaskCreated={onTaskCreated}
        />
      )}
    </PlaceFrame>
  );
}
