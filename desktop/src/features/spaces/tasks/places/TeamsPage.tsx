import type { ReactNode } from "react";
import { Lock, Plus } from "lucide-react";
import { Button, EmptyState, ListRow, RowGroupSection, Text } from "@misty-ui/desktop";
import type { SpaceTeam } from "@misty/work/tasks/taskTypes";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { TeamMenuItems } from "@/features/spaces/tasks/TasksSidebarTeams";
import { TeamMark } from "@/features/spaces/tasks/ToneIcon";
import { teamActions } from "@/features/spaces/tasks/useTeamActions";
import type { TasksPageState } from "@/features/spaces/tasks/useTasksPageState";
import { PlaceColumn, PlaceFrame } from "./PlaceFrame";

const people = (count: number) => (count === 1 ? "1 person" : `${count} people`);
const open = (team: SpaceTeam) => {
  const count = team.task_count - team.done_count;
  return count === 1 ? "1 open task" : `${count} open tasks`;
};

/** Every team of the Space, with a way into the ones the person isn't in. */
export function TeamsPage({ s, lead }: { s: TasksPageState; lead?: ReactNode }) {
  const { join } = teamActions(s);
  const section = (title: string, teams: SpaceTeam[]) =>
    teams.length ? (
      <RowGroupSection title={title} count={teams.length}>
        {teams.map((team) => (
          <ListRow
            key={team.id}
            leading={<TeamMark setups={s.data.setups} teamId={team.id} />}
            label={team.name}
            badge={
              team.private ? (
                <Text bare tone="muted" className="flex">
                  <Lock aria-label="Private" />
                </Text>
              ) : undefined
            }
            description={[people(team.member_count), open(team)].filter(Boolean).join(", ")}
            onOpen={() => s.go({ kind: "team_home", id: team.id })}
            menu={<TeamMenuItems s={s} team={team} />}
            trailing={
              team.role ? undefined : (
                <Button variant="secondary" size="sm" onClick={() => join(team)}>
                  Join
                </Button>
              )
            }
          />
        ))}
      </RowGroupSection>
    ) : null;
  return (
    <PlaceFrame
      label="Teams"
      toolbar={[
        <TasksHeader key="header" s={s} lead={lead}>
          {s.maker ? (
            <Button variant="primary" icon={Plus} onClick={() => s.setMakingTeam(true)}>
              New team
            </Button>
          ) : null}
        </TasksHeader>,
      ]}
    >
      {s.teams.length ? (
        <PlaceColumn>
          {section("Your teams", s.ownTeams)}
          {section(
            "Other teams",
            s.teams.filter((team) => !team.role),
          )}
        </PlaceColumn>
      ) : (
        <EmptyState
          title="No teams yet"
          action={s.maker ? { label: "New team", onClick: () => s.setMakingTeam(true) } : undefined}
        />
      )}
    </PlaceFrame>
  );
}
