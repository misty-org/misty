import type { ReactNode } from "react";
import { Settings2, Plus } from "lucide-react";
import {
  Button,
  FaceStack,
  ListRow,
  RowGroup,
  SectionHeading,
  TaskRow,
  Text,
  taskPriorities,
} from "@misty/ui";
import { cycleDays, cycleName, currentCycle } from "@misty/work/tasks/cycles";
import {
  defaultProjectLook,
  projectsShown,
  type ProjectShown,
} from "@misty/work/tasks/project_lists";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { startOfProject } from "@/features/spaces/tasks/NewProjectDialog";
import { TaskPersonFace } from "@/features/spaces/tasks/TaskFace";
import { taskFacts } from "@/features/spaces/tasks/TaskFacts";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { TeamMenuItems } from "@/features/spaces/tasks/TasksSidebarTeams";
import { CycleIcon, TeamMark } from "@/features/spaces/tasks/ToneIcon";
import { teamActions } from "@/features/spaces/tasks/use_team_actions";
import type { TaskPageActions } from "@/features/spaces/tasks/use_task_page_actions";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { CycleProgress } from "./CyclesPage";
import { PlaceColumn, PlaceFrame } from "./PlaceFrame";
import { ProjectRow } from "./ProjectList";
import { UpdateMessage } from "./ProjectUpdates";
import { Resources } from "./Resources";

const most = 5;
const projectFacts: readonly ProjectShown[] = ["health", "lead", "target", "tasks"];

/** The person's own tasks that want them soonest: by date, then by priority. */
const nextUp = (tasks: readonly SpaceTask[], me: string) =>
  tasks
    .filter(
      (task) =>
        task.assignee_user_id === me &&
        !task.archived_at &&
        (task.status === "todo" || task.status === "in_progress" || task.status === "in_review"),
    )
    .sort(
      (a, b) =>
        (a.due_on ?? "9999").localeCompare(b.due_on ?? "9999") ||
        taskPriorities.indexOf(a.priority) - taskPriorities.indexOf(b.priority),
    );

/** What is going on in the Space, or in one team: its links, its projects and how they're going. */
export function HomePage({
  s,
  a,
  lead,
  menu,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  lead?: ReactNode;
  menu(task: SpaceTask): ReactNode;
}) {
  const { team, work, me } = s;
  const people = s.people.of(s.place);
  const projects = projectsShown(
    work.projects.filter((project) => !team || project.team_ids.includes(team.id)),
    defaultProjectLook,
  );
  const active = projects.filter((project) => project.status === "in_progress");
  const listed = (active.length ? active : projects).slice(0, most);
  const updates = work.updates
    .flatMap((update) => {
      const project = projects.find((item) => item.id === update.project_id);
      return project ? [{ update, project }] : [];
    })
    .slice(0, 3);
  const cycle = team && currentCycle(work.cycles, team.id);
  const mine = nextUp(
    s.data.tasks.filter((task) => !team || task.team_id === team.id),
    me,
  );
  const leads = new Set(projects.flatMap((project) => project.lead_user_id ?? []));
  return (
    <PlaceFrame
      label={team ? team.name : `${s.space.name} home`}
      toolbar={[
        <TasksHeader
          key="header"
          s={s}
          lead={lead}
          menu={team ? <TeamMenuItems s={s} team={team} /> : undefined}
        >
          {team && !team.role ? (
            <Button variant="secondary" onClick={() => teamActions(s).join(team)}>
              Join team
            </Button>
          ) : null}
        </TasksHeader>,
      ]}
    >
      <PlaceColumn>
        <div className="grid min-w-0 gap-2">
          <span className="flex min-w-0 items-center gap-2.5">
            {team ? <TeamMark setups={s.data.setups} teamId={team.id} /> : null}
            <Text as="h1" size="title" weight="semibold" tone="bright">
              {team?.name ?? s.space.name}
            </Text>
          </span>
          {team?.description ? (
            <Text wrap tone="muted">
              {team.description}
            </Text>
          ) : null}
          {team ? (
            <span className="flex items-center gap-2">
              <Text size="meta" tone="muted">
                {team.member_count === 1 ? "1 person" : `${team.member_count} people`}
              </Text>
              {team.can_manage ? (
                <Button
                  variant="quiet"
                  size="sm"
                  icon={Settings2}
                  onClick={() => s.go({ kind: "settings", id: team.id })}
                >
                  Team settings
                </Button>
              ) : null}
            </span>
          ) : (
            <FaceStack
              label={people.members.length === 1 ? "1 person" : `${people.members.length} people`}
              people={[...people.members]
                .sort((x, y) => Number(leads.has(y.user_id)) - Number(leads.has(x.user_id)))
                .map((member) => ({
                  id: member.user_id,
                  name: member.name,
                  face: <TaskPersonFace userId={member.user_id} people={people} size="sm" />,
                }))}
            />
          )}
        </div>
        <Resources s={s} a={a} of={team ? { team_id: team.id } : {}} />
        {cycle ? (
          <section aria-label="Current cycle" className="grid min-w-0 gap-1">
            <SectionHeading kind="label" title="Current cycle" />
            <RowGroup>
              <ListRow
                leading={CycleIcon}
                label={cycleName(cycle)}
                description={cycleDays(cycle)}
                trailing={<CycleProgress cycle={cycle} />}
                onOpen={() => s.go({ kind: "cycle", id: cycle.id })}
              />
            </RowGroup>
          </section>
        ) : null}
        <section aria-label="Up next for you" className="grid min-w-0 gap-1">
          <SectionHeading
            kind="label"
            title="Up next for you"
            action={
              mine.length > most
                ? { label: "See all", onSelect: () => s.go({ kind: "mine" }, "mine") }
                : undefined
            }
          />
          {mine.length ? (
            <div className="-mx-2 grid">
              {mine.slice(0, most).map((task) => (
                <TaskRow
                  key={task.id}
                  {...taskFacts(task, people, s.data.labels, { chips: a.chips })}
                  status={task.status}
                  onOpen={() => a.open(task)}
                  menu={() => menu(task)}
                  data-task-id={task.id}
                />
              ))}
            </div>
          ) : (
            <Text size="meta" tone="muted" className="px-0.5">
              Nothing is waiting on you.
            </Text>
          )}
        </section>
        <section aria-label="Projects" className="@container/projects grid min-w-0 gap-1">
          <SectionHeading
            kind="label"
            title={active.length ? "Active projects" : "Projects"}
            count={active.length || projects.length || undefined}
            action={{
              label: "New project",
              icon: Plus,
              onSelect: () => s.setMakingProject(startOfProject(s)),
            }}
          />
          {listed.length ? (
            <RowGroup>
              {listed.map((project) => (
                <ProjectRow
                  key={project.id}
                  s={s}
                  a={a}
                  project={project}
                  shows={(fact) => projectFacts.includes(fact)}
                />
              ))}
            </RowGroup>
          ) : (
            <Text size="meta" tone="muted" className="px-0.5">
              No projects yet.
            </Text>
          )}
        </section>
        {updates.length ? (
          <section aria-label="Latest updates" className="grid min-w-0 gap-1">
            <SectionHeading kind="label" title="Latest updates" />
            {updates.map(({ update, project }) => (
              <UpdateMessage
                key={update.id}
                s={s}
                update={update}
                project={project}
                onProject={() => s.go({ kind: "project", id: project.id })}
              />
            ))}
          </section>
        ) : null}
        {team ? null : (
          <section aria-label="Teams" className="grid min-w-0 gap-1">
            <SectionHeading
              kind="label"
              title="Teams"
              count={s.teams.length}
              action={
                s.maker
                  ? { label: "New team", icon: Plus, onSelect: () => s.setMakingTeam(true) }
                  : undefined
              }
            />
            <RowGroup>
              {s.teams.map((item) => (
                <ListRow
                  key={item.id}
                  leading={<TeamMark setups={s.data.setups} teamId={item.id} />}
                  label={item.name}
                  description={item.description || undefined}
                  onOpen={() => s.go({ kind: "team_home", id: item.id })}
                  menu={<TeamMenuItems s={s} team={item} />}
                />
              ))}
            </RowGroup>
          </section>
        )}
      </PlaceColumn>
    </PlaceFrame>
  );
}
