import { useCallback, useEffect, useState, type ReactNode } from "react";
import { PanelRight } from "lucide-react";
import {
  ErrorState,
  IconButton,
  Input,
  Meter,
  PaneLoading,
  SectionHeading,
  Text,
  Button,
} from "@misty/ui";
import type { ProjectChange, SpaceProject } from "@misty/work/tasks/project_types";
import { projectShare } from "@misty/work/tasks/project_words";
import { PropertyButton, PropertyGroup } from "@/features/spaces/tasks/TaskProperties";
import { TasksHeader } from "@/features/spaces/tasks/TasksHeader";
import { TaskDescription, TaskTitleField } from "@/features/spaces/tasks/TaskWriting";
import { ProjectIcon, ToneIcon, iconNamed } from "@/features/spaces/tasks/ToneIcon";
import { ToneIconPicker } from "@/features/spaces/tasks/ToneIconPicker";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import type { TaskPageActions } from "@/features/spaces/tasks/use_task_page_actions";
import type { TasksPageState } from "@/features/spaces/tasks/use_tasks_page_state";
import { useTaskEvents } from "@/features/spaces/tasks/use_tasks";
import { PlaceColumn, PlaceFrame } from "./PlaceFrame";
import { ProjectFactPicker, projectFrom, type ProjectField } from "./ProjectFacts";
import { ProjectMenuItems, changeProject } from "./ProjectMenu";
import { ProjectMilestones } from "./ProjectMilestones";
import { UpdateComposer, UpdateMessage } from "./ProjectUpdates";
import { Resources } from "./Resources";

const detailFields: readonly ProjectField[] = [
  "status",
  "priority",
  "lead",
  "members",
  "start",
  "target",
  "teams",
  "repository",
];

/** A project's own text, which the list of projects leaves out. */
function useProjectDescription(spaceId: string, projectId: string) {
  const [text, setText] = useState<string>();
  const [failed, setFailed] = useState(false);
  const load = useCallback(() => {
    if (!projectId) return;
    tasksAPI.project(spaceId, projectId).then(
      ({ description }) => {
        setText(description);
        setFailed(false);
      },
      () => setFailed(true),
    );
  }, [spaceId, projectId]);
  useEffect(load, [load]);
  useTaskEvents([spaceId], (event) => {
    if (event.type.startsWith("project.")) load();
  });
  return { text, failed, load };
}

/** The facts of a project beside it, each changed where it stands. */
export function ProjectDetails({
  s,
  a,
  project,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  project: SpaceProject;
}) {
  const share = projectShare(project);
  return (
    <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pt-3 pr-4 pb-6 pl-2">
      <PropertyGroup title="Properties">
        {detailFields.map((field) => (
          <ProjectFactPicker
            key={field}
            field={field}
            project={project}
            from={projectFrom(s)}
            onChange={(change) => changeProject(s, a, project, change)}
            button={(fact) => <PropertyButton {...fact} />}
          />
        ))}
      </PropertyGroup>
      <section aria-label="Progress" className="grid min-w-0 gap-1.5">
        <SectionHeading title="Progress" />
        <div className="grid gap-1.5 px-2">
          <Meter label="Tasks done" share={share / 100} progress />
          <Text size="meta" tone="muted">
            {`${project.done_count} of ${project.task_count} done, ${project.started_count} in progress`}
          </Text>
        </div>
      </section>
    </div>
  );
}

/** What a project is for and how it's going. Its tasks are the tab beside this one. */
export function ProjectPage({
  s,
  a,
  lead,
  tabs,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  lead?: ReactNode;
  /** The bar with the project's tabs. */
  tabs: ReactNode;
}) {
  const project = s.list.project;
  const projectId = project?.id ?? "";
  const { text, failed, load } = useProjectDescription(s.place, projectId);
  const [writing, setWriting] = useState(false);
  const [everyUpdate, setEveryUpdate] = useState(false);
  const { loadClosed } = s.data;
  const { sources, closed } = s;
  // How far each milestone is takes the finished tasks too.
  const counts = Boolean(project?.milestones.length) && !closed;
  useEffect(() => {
    if (counts) void loadClosed(sources).catch(() => undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [counts, sources]);
  if (!project) return <PaneLoading label="Loading project" />;
  const change = (next: ProjectChange) => s.work.changeProject(project, next);
  const updates = s.work.updates.filter((update) => update.project_id === project.id);
  const shown = everyUpdate ? updates : updates.slice(0, 1);
  const tasks = s.allKnown.filter((task) => task.project_id === project.id && !task.archived_at);
  return (
    <PlaceFrame
      label={project.name}
      toolbar={[
        <TasksHeader
          key="header"
          s={s}
          lead={lead}
          menu={
            <ProjectMenuItems s={s} a={a} project={project} onUpdate={() => setWriting(true)} />
          }
        >
          <IconButton
            variant={s.details ? "secondary" : undefined}
            label={s.details ? "Close details" : "Open details"}
            shortcut="⌘I"
            aria-pressed={s.details}
            onClick={() => s.setDetails(!s.details)}
          >
            <PanelRight />
          </IconButton>
        </TasksHeader>,
        tabs,
      ]}
      end={
        s.details
          ? {
              id: "project-details",
              label: "Resize the details",
              width: 300,
              minWidth: 220,
              maxWidth: 420,
              narrow: "hide",
              content: <ProjectDetails s={s} a={a} project={project} />,
            }
          : null
      }
    >
      <PlaceColumn>
        <div className="grid min-w-0 gap-2">
          <span className="flex">
            <ToneIconPicker
              label="Project"
              icon={project.icon}
              tone={project.tone}
              onPick={(next) => changeProject(s, a, project, next)}
              trigger={
                <IconButton label="Project icon" variant="secondary">
                  <ToneIcon icon={iconNamed(project.icon, ProjectIcon)} tone={project.tone} />
                </IconButton>
              }
            />
          </span>
          <TaskTitleField
            key={project.id}
            title={project.name}
            editable
            onSave={(name) => change({ name })}
          />
          <Input
            key={`${project.id}:${project.summary}`}
            variant="bare"
            defaultValue={project.summary}
            placeholder="Add a short summary…"
            aria-label="Summary"
            className="-mx-1.5"
            maxLength={240}
            onBlur={(event) => {
              const summary = event.target.value.trim();
              if (summary !== project.summary) void change({ summary }).catch(() => undefined);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === "Escape") event.currentTarget.blur();
            }}
          />
        </div>
        <section aria-label="Updates" className="grid min-w-0 gap-2">
          <SectionHeading
            kind="label"
            title={everyUpdate ? "Updates" : "Latest update"}
            action={
              writing
                ? undefined
                : { label: "Write update", showLabel: true, onSelect: () => setWriting(true) }
            }
          />
          {writing ? (
            <UpdateComposer s={s} project={project} onDone={() => setWriting(false)} />
          ) : null}
          {shown.length ? (
            shown.map((update) => (
              <UpdateMessage key={update.id} s={s} update={update} project={project} />
            ))
          ) : writing ? null : (
            <Text size="meta" tone="muted" className="px-0.5">
              Say how it's going, so nobody has to ask.
            </Text>
          )}
          {updates.length > 1 ? (
            <span className="flex">
              <Button variant="quiet" size="sm" onClick={() => setEveryUpdate(!everyUpdate)}>
                {everyUpdate ? "Only the latest" : `All ${updates.length} updates`}
              </Button>
            </span>
          ) : null}
        </section>
        <section aria-label="Description" className="grid min-w-0 gap-1">
          <SectionHeading kind="label" title="Description" />
          <div className="px-0.5">
            {text === undefined ? (
              failed ? (
                <ErrorState
                  inline
                  title="The description couldn't load"
                  action={{ label: "Try again", onClick: load }}
                />
              ) : (
                <PaneLoading inline label="Loading description" />
              )
            ) : (
              <TaskDescription
                key={project.id}
                spaceId={s.place}
                taskId={project.id}
                description={text}
                editable
                onSave={(description) => change({ description })}
                knownTasks={() =>
                  new Map(
                    s.allKnown.map((item) => [
                      item.key,
                      { id: item.id, key: item.key, title: item.title },
                    ]),
                  )
                }
                onOpenTask={(task) => a.openById(task.id)}
              />
            )}
          </div>
        </section>
        <ProjectMilestones s={s} a={a} project={project} tasks={tasks} />
        <Resources s={s} a={a} of={{ project_id: project.id }} />
      </PlaceColumn>
    </PlaceFrame>
  );
}
