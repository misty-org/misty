import {
  EmptyState,
  ErrorState,
  ListRow,
  PaneLoading,
  PriorityMark,
  RingMeter,
  SectionHeading,
  TaskBoard,
  TaskBoardColumn,
  TaskCard,
  TaskChip,
  TaskGroupCard,
  TaskStatusMark,
  TaskTimeline,
  Text,
  Tooltip,
  cn,
  type ScheduledTask,
  dayString,
} from "@misty/ui";
import { Diamond, Plus } from "lucide-react";
import {
  projectGroups,
  projectsShown,
  type ProjectGroup,
  type ProjectLook,
  type ProjectShown,
} from "@misty/work/tasks/project_lists";
import {
  projectIsOpen,
  type ProjectChange,
  type SpaceProject,
} from "@misty/work/tasks/project_types";
import { healthNames, projectShare, projectStatusMarks } from "@misty/work/tasks/project_words";
import { plainDay } from "@misty/work/tasks/task_dates";
import type { TaskPriority } from "@misty/work/tasks/task_types";
import { TaskPersonFace } from "@/features/spaces/tasks/TaskFace";
import { ProjectMark, TeamMark } from "@/features/spaces/tasks/ToneIcon";
import type { TaskPageActions } from "@/features/spaces/tasks/use_task_page_actions";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { HealthMark, projectChoiceIcon } from "@/features/spaces/tasks/WorkOptions";
import { ProjectFactPicker, projectFrom } from "./ProjectFacts";
import { ProjectMenuItems, changeProject } from "./ProjectMenu";

/** The columns at a row's end and how wide each is, so they line up down the list. */
const columns: readonly { fact: ProjectShown; name: string; width: string }[] = [
  { fact: "milestone", name: "Milestone", width: "w-32 @max-[56rem]/projects:hidden" },
  { fact: "team", name: "Team", width: "w-28 @max-[50rem]/projects:hidden" },
  { fact: "health", name: "Health", width: "w-24 @max-[40rem]/projects:hidden" },
  { fact: "priority", name: "Priority", width: "w-16 @max-[34rem]/projects:hidden" },
  { fact: "lead", name: "Lead", width: "w-10" },
  { fact: "members", name: "Members", width: "w-20 @max-[44rem]/projects:hidden" },
  { fact: "created", name: "Created", width: "w-20 @max-[60rem]/projects:hidden" },
  { fact: "updated", name: "Updated", width: "w-20 @max-[60rem]/projects:hidden" },
  { fact: "start", name: "Start", width: "w-24 @max-[48rem]/projects:hidden" },
  { fact: "target", name: "Target", width: "w-24 @max-[30rem]/projects:hidden" },
  { fact: "tasks", name: "Tasks", width: "w-16" },
];
const cell = "flex shrink-0 items-center";

/** The first milestone that isn't behind yet. */
const nextMilestone = (project: SpaceProject) => {
  const today = new Date().toISOString().slice(0, 10);
  return (
    project.milestones.find((item) => !item.target_on || item.target_on >= today) ??
    project.milestones.at(-1)
  );
};

const when = (at: string) => (
  <Text size="meta" tone="muted">
    {plainDay(dayString(new Date(at)))}
  </Text>
);

export function ProjectRow({
  s,
  a,
  project,
  shows,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  project: SpaceProject;
  shows(fact: ProjectShown): boolean;
}) {
  const from = projectFrom(s);
  const change = (next: ProjectChange) => changeProject(s, a, project, next);
  const share = projectShare(project);
  const milestone = nextMilestone(project);
  const late =
    project.target_on && projectIsOpen(project) && project.target_on < dayString(new Date());
  const cells: Record<Exclude<ProjectShown, "summary">, React.ReactNode> = {
    milestone: milestone ? (
      <Text size="meta" tone="muted" className="min-w-0">
        {milestone.name}
      </Text>
    ) : null,
    team: (
      <span className="flex min-w-0 items-center gap-1.5">
        <TeamMark setups={s.data.setups} teamId={project.team_ids[0] ?? ""} />
        <Text size="meta" tone="muted" className="min-w-0">
          {s.teams
            .filter((team) => project.team_ids.includes(team.id))
            .map((team) => team.name)
            .join(", ")}
        </Text>
      </span>
    ),
    health: project.health ? (
      <span className="flex items-center gap-1.5">
        <HealthMark health={project.health} />
        <Text size="meta" tone="muted">
          {healthNames[project.health]}
        </Text>
      </span>
    ) : null,
    priority: (
      <ProjectFactPicker
        field="priority"
        project={project}
        from={from}
        onChange={change}
        button={({ label }) => (
          <TaskChip label={label}>
            <PriorityMark priority={project.priority} />
          </TaskChip>
        )}
      />
    ),
    lead: (
      <ProjectFactPicker
        field="lead"
        project={project}
        from={from}
        onChange={change}
        button={({ label }) => (
          <TaskChip label={label}>
            <TaskPersonFace userId={project.lead_user_id} people={from.people} />
          </TaskChip>
        )}
      />
    ),
    members: (
      <ProjectFactPicker
        field="members"
        project={project}
        from={from}
        onChange={change}
        button={({ label }) => (
          <TaskChip label={label}>
            {project.member_ids.length ? (
              project.member_ids
                .slice(0, 3)
                .map((id) => <TaskPersonFace key={id} userId={id} people={from.people} />)
            ) : (
              <Text size="meta" tone="muted">
                –
              </Text>
            )}
          </TaskChip>
        )}
      />
    ),
    created: when(project.created_at),
    updated: when(project.updated_at),
    start: (
      <ProjectFactPicker
        field="start"
        project={project}
        from={from}
        onChange={change}
        button={({ label }) => (
          <TaskChip label={label}>
            <Text size="meta" tone="muted">
              {project.start_on ? plainDay(project.start_on) : "–"}
            </Text>
          </TaskChip>
        )}
      />
    ),
    target: (
      <ProjectFactPicker
        field="target"
        project={project}
        from={from}
        onChange={change}
        button={({ label }) => (
          <TaskChip label={label}>
            <Text size="meta" tone={late ? "failed" : "muted"}>
              {project.target_on ? plainDay(project.target_on) : "–"}
            </Text>
          </TaskChip>
        )}
      />
    ),
    tasks: (
      <Tooltip content={`${project.done_count} of ${project.task_count} tasks done`}>
        <span className="flex items-center gap-1.5">
          <RingMeter value={share / 100} high={1} />
          <Text size="meta" tone="muted" className="tabular-nums">
            {`${share}%`}
          </Text>
        </span>
      </Tooltip>
    ),
  };
  return (
    <ListRow
      leading={<ProjectMark project={project} />}
      label={project.name}
      description={shows("summary") && project.summary ? project.summary : undefined}
      onOpen={() => s.go({ kind: "project", id: project.id })}
      menu={<ProjectMenuItems s={s} a={a} project={project} />}
      trailing={
        <span className="flex items-center gap-2">
          {columns
            .filter(({ fact }) => shows(fact))
            .map(({ fact, width }) => (
              <span key={fact} className={cn(cell, width)}>
                {cells[fact as Exclude<ProjectShown, "summary">]}
              </span>
            ))}
          <ProjectFactPicker
            field="status"
            project={project}
            from={from}
            onChange={change}
            button={({ label }) => (
              <TaskChip label={label}>
                <TaskStatusMark status={projectStatusMarks[project.status]} />
              </TaskChip>
            )}
          />
        </span>
      }
    />
  );
}

/** What each value of a group stands for, as a change to what is dropped in it. */
const changeTo = ({ subject, value }: ProjectGroup): ProjectChange | undefined => {
  switch (subject) {
    case "status":
      return { status: value as SpaceProject["status"] };
    case "priority":
      return { priority: value as TaskPriority };
    case "lead":
      return { lead_user_id: value === "none" ? "" : value };
    case "team":
      return { team_ids: [value!] };
    default:
      return undefined;
  }
};

/** Projects as a list, a board or over time. */
export function ProjectList({
  s,
  a,
  projects,
  look,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  projects: readonly SpaceProject[];
  look: ProjectLook;
}) {
  const { work } = s;
  if (!work.projectsReady)
    return work.projectsError ? (
      <ErrorState
        title="Projects couldn't load"
        action={{ label: "Try again", onClick: () => work.reload(["projects"]) }}
      />
    ) : (
      <PaneLoading label="Loading projects" />
    );
  const from = projectFrom(s);
  const shown = projectsShown(projects, look);
  const start = () => s.setMakingProject(s.team ? { team_ids: [s.team.id] } : {});
  if (!shown.length)
    return projects.length ? (
      <EmptyState title="No projects match" />
    ) : (
      <EmptyState
        title="No projects yet"
        explain
        line="A project is a piece of work with an end, such as a launch. Give it a lead and a date, put tasks in it, and tell everyone how it's going."
        action={{ label: "New project", onClick: start }}
      />
    );
  const shows = (fact: ProjectShown) => !look.hidden.includes(fact);
  if (look.layout === "timeline") {
    const dated: ScheduledTask[] = shown.flatMap((project) => {
      const end = project.target_on ?? project.start_on;
      return end
        ? [
            {
              id: project.id,
              taskKey: "",
              title: project.name,
              status: projectStatusMarks[project.status],
              start: (project.start_on ?? end) as ScheduledTask["start"],
              end: end as ScheduledTask["end"],
              detail: `${projectShare(project)}% done`,
            },
          ]
        : [];
    });
    return dated.length ? (
      <TaskTimeline
        label="Projects over time"
        from={s.timelineFrom}
        onFromChange={s.setTimelineFrom}
        items={dated}
        onOpen={(id) => s.go({ kind: "project", id })}
        onChange={(id, start_on, target_on) => {
          const project = shown.find((item) => item.id === id);
          if (project)
            changeProject(s, a, project, { start_on, target_on }, `Moved ${project.name}`);
        }}
      />
    ) : (
      <EmptyState
        title="No projects with dates"
        explain
        line="Give a project a start or a target date to see it here."
      />
    );
  }
  const groups = projectGroups(shown, look.groupBy, {
    teams: s.teams,
    members: from.people.members,
  }).filter(
    (group) => group.projects.length || (look.layout === "board" && look.groupBy === "status"),
  );
  const markOf = ({ subject, value }: ProjectGroup) =>
    subject ? projectChoiceIcon(subject, value!, from) : undefined;
  const startIn = (group: ProjectGroup) => {
    const { lead_user_id, status, priority, team_ids } = changeTo(group) ?? {};
    s.setMakingProject({
      ...(s.team ? { team_ids: [s.team.id] } : {}),
      ...(status ? { status } : {}),
      ...(priority ? { priority } : {}),
      ...(lead_user_id ? { lead_user_id } : {}),
      ...(team_ids ? { team_ids } : {}),
    });
  };
  if (look.layout === "board" && look.groupBy !== "none")
    return (
      <TaskBoard
        label="Projects"
        className="min-h-0 flex-1 px-2 pb-4"
        sortedBy={look.sort.field === "manual" ? undefined : look.sort.field}
        onMove={(id, column) => {
          const project = shown.find((item) => item.id === id);
          const group = groups.find((item) => item.key === column);
          const change = group && changeTo(group);
          if (project && change && !group.projects.includes(project))
            changeProject(s, a, project, change, `Moved ${project.name} to ${group.title}`);
        }}
      >
        {groups.map((group) => (
          <TaskBoardColumn
            key={group.key}
            id={group.key}
            mark={markOf(group)}
            title={group.title}
            count={group.projects.length}
            onAdd={changeTo(group) ? () => startIn(group) : undefined}
            addLabel="New project"
          >
            {group.projects.map((project) => (
              <TaskCard
                key={project.id}
                id={project.id}
                taskKey=""
                hideKey
                title={project.name}
                status={projectStatusMarks[project.status]}
                showStatus={look.groupBy !== "status"}
                priority={shows("priority") ? project.priority : "none"}
                assignee={
                  shows("lead") ? (
                    <TaskPersonFace userId={project.lead_user_id} people={from.people} />
                  ) : undefined
                }
                due={shows("target") && project.target_on ? plainDay(project.target_on) : undefined}
                subtasks={
                  shows("tasks") && project.task_count
                    ? { done: project.done_count, total: project.task_count }
                    : undefined
                }
                places={[
                  ...(shows("health") && project.health
                    ? [
                        {
                          name: healthNames[project.health],
                          mark: <HealthMark health={project.health} />,
                        },
                      ]
                    : []),
                  ...(shows("milestone") && nextMilestone(project)
                    ? [
                        {
                          name: nextMilestone(project)!.name,
                          mark: <Diamond aria-hidden="true" />,
                        },
                      ]
                    : []),
                ]}
                onOpen={() => s.go({ kind: "project", id: project.id })}
                menuLabel={`Actions for ${project.name}`}
                menu={() => <ProjectMenuItems s={s} a={a} project={project} />}
              />
            ))}
          </TaskBoardColumn>
        ))}
      </TaskBoard>
    );
  return (
    <div className="@container/projects flex w-full min-w-0 flex-col gap-1 px-(--ui-page-inset) pb-16">
      <div aria-hidden="true" className="flex h-8 items-center gap-2 pr-16.5 pl-2">
        <Text size="meta" tone="muted" className="min-w-0 flex-1">
          Name
        </Text>
        {columns
          .filter(({ fact }) => shows(fact))
          .map(({ fact, name, width }) => (
            <span key={fact} className={cn(cell, width)}>
              <Text size="meta" tone="muted">
                {name}
              </Text>
            </span>
          ))}
      </div>
      {groups.map((group) =>
        look.groupBy === "none" ? (
          <div key={group.key} className="grid gap-0.5">
            {group.projects.map((project) => (
              <ProjectRow key={project.id} s={s} a={a} project={project} shows={shows} />
            ))}
          </div>
        ) : (
          <TaskGroupCard
            key={group.key}
            header={
              <SectionHeading
                as="h3"
                title={group.title}
                mark={markOf(group)}
                count={group.projects.length}
                action={
                  changeTo(group)
                    ? { label: "New project", icon: Plus, onSelect: () => startIn(group) }
                    : undefined
                }
              />
            }
          >
            {group.projects.map((project) => (
              <ProjectRow key={project.id} s={s} a={a} project={project} shows={shows} />
            ))}
          </TaskGroupCard>
        ),
      )}
    </div>
  );
}
