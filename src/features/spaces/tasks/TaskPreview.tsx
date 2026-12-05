import { useEffect, useState } from "react";
import {
  ErrorState,
  PaneLoading,
  PriorityMark,
  PropertyList,
  TaskStatusMark,
  Text,
  taskPriorityName,
  taskStatusName,
} from "@misty/ui";
import { MistyMarkdown } from "@/features/agents";
import { PersonOrAgentFace, assigneeName, useTaskPeople } from "./TaskFace";
import { fullDay } from "./task_dates";
import { tasksAPI } from "./tasks_api";
import type { TaskDetail } from "./task_types";

type Loaded = { key: string; detail?: TaskDetail; failed?: boolean };

/**
 * A task as it stands, to read only: its status, priority, who has it and when it's due as plain
 * values, then its description and subtasks. Nothing here changes the task; opening it does.
 */
export function TaskPreview({ spaceId, taskId }: { spaceId: string; taskId: string }) {
  const key = `${spaceId}:${taskId}`;
  const [loaded, setLoaded] = useState<Loaded>({ key: "" });
  const [attempt, setAttempt] = useState(0);
  const people = useTaskPeople(spaceId);
  useEffect(() => {
    let live = true;
    tasksAPI.task(spaceId, taskId).then(
      (detail) => live && setLoaded({ key, detail }),
      () => live && setLoaded({ key, failed: true }),
    );
    return () => {
      live = false;
    };
  }, [key, spaceId, taskId, attempt]);
  if (loaded.key === key && loaded.failed)
    return (
      <ErrorState
        inline
        title="This task couldn't load"
        action={{ label: "Try again", onClick: () => setAttempt((value) => value + 1) }}
      />
    );
  const detail = loaded.key === key ? loaded.detail : undefined;
  if (!detail) return <PaneLoading label="Opening the task" />;
  const { task, subtasks } = detail;
  const assignee = assigneeName(task, people);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto">
      <Text size="title" weight="semibold" tone="bright" wrap>
        {task.key} {task.title}
      </Text>
      <PropertyList
        layout="info"
        items={[
          {
            label: "Status",
            value: (
              <span className="flex items-center gap-2">
                <TaskStatusMark status={task.status} bare />
                {taskStatusName(task.status)}
              </span>
            ),
            full: taskStatusName(task.status),
          },
          {
            label: "Priority",
            value: (
              <span className="flex items-center gap-2">
                <PriorityMark priority={task.priority} bare />
                {taskPriorityName(task.priority)}
              </span>
            ),
            full: taskPriorityName(task.priority),
          },
          ...(assignee
            ? [
                {
                  label: "Assignee",
                  value: (
                    <span className="flex items-center gap-2">
                      <PersonOrAgentFace
                        userId={task.assignee_user_id}
                        agentId={task.assignee_agent_id}
                        people={people}
                        size="glyph"
                      />
                      {assignee}
                    </span>
                  ),
                  full: assignee,
                },
              ]
            : []),
          ...(task.due_on ? [{ label: "Due", value: fullDay(task.due_on) }] : []),
        ]}
      />
      {task.description.trim() ? <MistyMarkdown>{task.description}</MistyMarkdown> : null}
      {subtasks.length ? (
        <PropertyList
          layout="info"
          label="Subtasks"
          items={subtasks.map((subtask) => ({
            id: subtask.id,
            label: subtask.key,
            value: (
              <span className="flex items-center gap-2">
                <TaskStatusMark status={subtask.status} bare />
                {subtask.title}
              </span>
            ),
            full: subtask.title,
          }))}
        />
      ) : null}
    </div>
  );
}
