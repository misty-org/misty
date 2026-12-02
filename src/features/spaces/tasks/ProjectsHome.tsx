import { Plus } from "lucide-react";
import { useEffect, useState } from "react";
import {
  ActivityItem,
  Button,
  HomeSection,
  LetterTile,
  ListRowSkeleton,
  Meter,
  Pressable,
  Surface,
  TaskRow,
  TaskWeek,
  Text,
  ErrorState,
  addDays,
  dayDate,
  dayString,
  homeSplitClass,
  projectIcons,
  taskIsClosed,
  taskPriorityName,
  taskStatusName,
  useNow,
  type TaskPriority,
  type TaskStatus,
  type TaskWeekDay,
} from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { useTaskEvents } from "./use_tasks";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { said, who } from "./TaskConversation";
import { plainDay } from "./task_dates";
import type { ProjectSetup, SpaceProject, SpaceTask, TaskFeedItem, TaskLabel } from "./task_types";

const dayLine = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  month: "long",
  day: "numeric",
});
const weekdayShort = new Intl.DateTimeFormat(undefined, { weekday: "short" });
const weekdayLong = new Intl.DateTimeFormat(undefined, { weekday: "long" });
const shortDate = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const fullMoment = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });
const timeWords = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

export function agoWords(at: string, now: number) {
  const minutes = Math.round((new Date(at).getTime() - now) / 60000);
  if (Math.abs(minutes) < 60) return timeWords.format(minutes, "minute");
  const hours = Math.round(minutes / 60);
  if (Math.abs(hours) < 24) return timeWords.format(hours, "hour");
  return timeWords.format(Math.round(hours / 24), "day");
}

function greeting(now: number) {
  const hour = new Date(now).getHours();
  if (hour >= 5 && hour < 12) return "Good morning";
  if (hour >= 12 && hour < 18) return "Good afternoon";
  return "Good evening";
}

function dueText(day: string, today: string) {
  const days = Math.round((dayDate(day).getTime() - dayDate(today).getTime()) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Tomorrow";
  if (days > 1 && days < 7) return weekdayLong.format(dayDate(day));
  return shortDate.format(dayDate(day));
}

function action(item: TaskFeedItem, people: TaskPeople, labels: TaskLabel[]) {
  const data = item.data ?? {};
  const to = typeof data.to === "string" ? data.to : "";
  const from = typeof data.from === "string" ? data.from : "";
  switch (item.kind) {
    case "comment":
      return "commented";
    case "created":
      return "created this task";
    case "status":
      return from
        ? `changed status from ${taskStatusName(from as TaskStatus)} to ${taskStatusName(to as TaskStatus)}`
        : `changed status to ${taskStatusName(to as TaskStatus)}`;
    case "priority":
      return from
        ? `changed priority from ${taskPriorityName(from as TaskPriority)} to ${taskPriorityName(to as TaskPriority)}`
        : `set priority to ${taskPriorityName(to as TaskPriority)}`;
    case "assignee": {
      const user = typeof data.user_id === "string" ? data.user_id : "";
      const agent = typeof data.agent_id === "string" ? data.agent_id : "";
      if (!user && !agent) return "unassigned the task";
      if (user && user === item.actor_user_id) return "assigned the task to themselves";
      return `assigned the task to ${who(people, user, agent)}`;
    }
    case "due":
      if (!to) return "cleared the due date";
      return from
        ? `changed due date from ${plainDay(from)} to ${plainDay(to)}`
        : `set due date to ${plainDay(to)}`;
    case "title":
      return from ? `changed title from “${from}” to “${to}”` : "changed the title";
    case "moved":
      return `moved the task to ${String(data.to_project ?? "another project")}`;
    default:
      return said(
        {
          id: 0,
          kind: item.kind,
          data,
          created_at: item.created_at,
          actor_user_id: item.actor_user_id,
        },
        people,
        labels,
      ).replace(/\bit\b/, "the task");
  }
}

export function ProjectsHome({
  spaceId,
  me,
  tasks,
  projects,
  setups,
  people,
  labels,
  onOpenTask,
  onOpenProject,
  onMine,
  onNewTask,
  onNewProject,
}: {
  spaceId: string;
  me: string;
  tasks: SpaceTask[];
  projects: SpaceProject[];
  setups: ProjectSetup[];
  people: TaskPeople;
  labels: TaskLabel[];
  onOpenTask(taskId: string): void;
  onOpenProject(projectId: string): void;
  onMine(): void;
  onNewTask(): void;
  onNewProject(): void;
}) {
  const now = useNow();
  const [feed, setFeed] = useState<TaskFeedItem[] | null>(null);
  const [feedFailed, setFeedFailed] = useState(false);
  const [reload, setReload] = useState(0);
  useTaskEvents(spaceId, () => setReload((count) => count + 1));
  useEffect(() => {
    let live = true;
    tasksAPI.feed(spaceId, false).then(
      (result) => {
        if (!live) return;
        setFeedFailed(false);
        setFeed(result.items.slice(0, 8));
      },
      () => live && setFeedFailed(true),
    );
    return () => {
      live = false;
    };
  }, [spaceId, reload]);
  const today = dayString(new Date(now));
  const mine = tasks
    .filter(
      (task) =>
        task.assignee_user_id === me && task.status !== "backlog" && !taskIsClosed(task.status),
    )
    .sort(
      (a, b) =>
        (a.due_on ?? "9999").localeCompare(b.due_on ?? "9999") || a.rank.localeCompare(b.rank),
    );
  const days: TaskWeekDay[] = Array.from({ length: 7 }, (_, index) => {
    const date = dayString(addDays(dayDate(today), index - 3));
    return {
      date,
      label: date === today ? "Today" : weekdayShort.format(dayDate(date)),
      number: date === today ? undefined : String(dayDate(date).getDate()),
      today: date === today,
      past: date < today,
      tasks: mine
        .filter((task) => task.due_on === date)
        .map((task) => ({ id: task.id, taskKey: task.key, title: task.title })),
    };
  });
  const live = projects.filter((project) => !project.archived_at);
  const projectName = (id: string) => projects.find((project) => project.id === id)?.name;
  return (
    <div className="@container min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto flex w-full max-w-5xl flex-col gap-9 px-10 py-10">
        <header className="flex items-end justify-between gap-4">
          <span className="flex min-w-0 flex-col gap-1.5">
            <Text size="meta" weight="medium" tone="muted">
              {dayLine.format(new Date(now))}
            </Text>
            <Text as="h1" size="display" weight="semibold" tone="bright">
              {greeting(now)}
            </Text>
          </span>
          <Button variant="primary" icon={Plus} onClick={live.length ? onNewTask : onNewProject}>
            {live.length ? "New task" : "New project"}
          </Button>
        </header>
        <TaskWeek days={days} onOpen={onOpenTask} />
        <div className={homeSplitClass}>
          <div className="flex min-w-0 flex-col gap-9">
            <HomeSection
              title="Up next"
              ruled
              detail={mine.length ? `${mine.length} assigned to you` : undefined}
              action={
                <Button variant="quiet" size="sm" onClick={onMine}>
                  View all
                </Button>
              }
            >
              {mine.length ? (
                <div className="flex flex-col">
                  {mine.slice(0, 5).map((task) => (
                    <TaskRow
                      key={task.id}
                      taskKey={task.key}
                      title={task.title}
                      priority={task.priority}
                      status={task.status}
                      place={projectName(task.project_id)}
                      due={task.due_on ? dueText(task.due_on, today) : undefined}
                      dueTone={
                        task.due_on && task.due_on < today
                          ? "overdue"
                          : task.due_on === today
                            ? "today"
                            : undefined
                      }
                      dueLabel={task.due_on ? `Due ${plainDay(task.due_on)}` : undefined}
                      onOpen={() => onOpenTask(task.id)}
                    />
                  ))}
                </div>
              ) : (
                <Text size="control" tone="muted" className="py-6">
                  Nothing assigned to you
                </Text>
              )}
            </HomeSection>
            <HomeSection title="Your projects" ruled>
              {live.length ? (
                <div className="grid gap-3 @min-[32rem]:grid-cols-3">
                  {live.slice(0, 3).map((project) => {
                    const share = project.task_count ? project.done_count / project.task_count : 0;
                    const icon = setups.find((setup) => setup.project_id === project.id)?.icon;
                    const Glyph = icon ? projectIcons[icon] : undefined;
                    return (
                      <Pressable
                        key={project.id}
                        wash="card"
                        onClick={() => onOpenProject(project.id)}
                        className="rounded-lg"
                      >
                        <Surface
                          tone="none"
                          edge="hairline"
                          radius="lg"
                          className="flex flex-col gap-3.5 p-3.5"
                        >
                          <span className="flex min-w-0 items-center gap-2">
                            {Glyph ? (
                              <Text bare tone="muted" className="flex shrink-0">
                                <Glyph aria-hidden />
                              </Text>
                            ) : (
                              <LetterTile name={project.name} size="glyph" />
                            )}
                            <Text
                              size="control"
                              weight="medium"
                              tone="bright"
                              className="min-w-0 flex-1"
                            >
                              {project.name}
                            </Text>
                            <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
                              {`${Math.round(share * 100)}%`}
                            </Text>
                          </span>
                          <Meter label={`${project.name} done`} share={share} progress />
                          <Text size="caption" tone="muted">
                            {project.task_count === 1 ? "1 task" : `${project.task_count} tasks`}
                          </Text>
                        </Surface>
                      </Pressable>
                    );
                  })}
                </div>
              ) : (
                <Surface
                  tone="card"
                  edge="hairline"
                  radius="lg"
                  className="flex flex-col items-start gap-1 p-5"
                >
                  <Text size="control" weight="medium" tone="bright">
                    No projects yet
                  </Text>
                  <Text size="control" tone="muted">
                    Get started by creating your first project.
                  </Text>
                  <span className="mt-3 flex">
                    <Button variant="secondary" size="sm" icon={Plus} onClick={onNewProject}>
                      Create project
                    </Button>
                  </span>
                </Surface>
              )}
            </HomeSection>
          </div>
          <HomeSection title="Activity" ruled>
            {feedFailed && feed === null ? (
              <ErrorState
                title="Activity couldn't load"
                action={{ label: "Try again", onClick: () => setReload((count) => count + 1) }}
              />
            ) : feed === null ? (
              <ListRowSkeleton label="Activity" rows={3} />
            ) : feed.length ? (
              <ul className="flex flex-col gap-4 pt-4">
                {feed.map((item) => (
                  <ActivityItem
                    key={item.id}
                    face={
                      <PersonOrAgentFace
                        userId={item.actor_user_id}
                        agentId={item.actor_agent_id}
                        people={people}
                        size="xs"
                      />
                    }
                    actor={who(people, item.actor_user_id, item.actor_agent_id, item.actor_github)}
                    action={action(item, people, labels)}
                    body={item.kind === "comment" ? item.body?.replace(/\s+/g, " ") : undefined}
                    subject={{
                      label: item.task.key,
                      detail: item.task.title,
                      onOpen: () => onOpenTask(item.task.id),
                    }}
                    at={agoWords(item.created_at, now)}
                    atLabel={fullMoment.format(new Date(item.created_at))}
                  />
                ))}
              </ul>
            ) : (
              <Text size="control" tone="muted" className="pt-4">
                Nothing has happened in the last 30 days.
              </Text>
            )}
          </HomeSection>
        </div>
      </div>
    </div>
  );
}
