import type { DayString, TaskPriority, TaskStatus } from "@misty/ui-native";

/** A list of tasks in a Space. Its key starts every task's own, such as STO-41. */
export type Project = { id: string; spaceId: string; name: string; key: string };

/** `color` is Finder's tag number, 1 to 7. */
export type Label = { id: string; spaceId: string; name: string; color: number };

/** What a person sets on a task, before it exists or after. */
export type TaskFields = {
  projectId: string;
  status: TaskStatus;
  priority: TaskPriority;
  assigneeId?: string;
  labelIds: string[];
  startOn?: DayString;
  dueOn?: DayString;
};

export type Task = TaskFields & {
  id: string;
  number: number;
  title: string;
  description: string;
  /** The task this is a part of. */
  parentId?: string;
  archived?: boolean;
};

export type TaskChange = Partial<Omit<Task, "id" | "number">>;

export type TaskComment = { id: string; taskId: string; authorId: string; at: number; text: string; edited?: boolean };

/** What was changed: the task itself when it was made, or one part of it. A status or priority says what it became. */
export type TaskEventPart =
  | { kind: "status"; to: TaskStatus }
  | { kind: "priority"; to: TaskPriority }
  | { kind: "created" | "title" | "description" | "assignee" | "labels" | "start" | "due" | "project" | "archived" };

/** Something that was changed, with the words that follow the person's name. */
export type TaskEvent = TaskEventPart & { id: string; taskId: string; actorId: string; at: number; text: string };

/** `fromId` blocks `toId`, or the two are only related. */
export type TaskRelation = { id: string; kind: "blocks" | "related"; fromId: string; toId: string };

export type TaskGrouping = "status" | "due" | "project";
export type TaskFilter = { priorities: TaskPriority[]; labelIds: string[]; assigneeIds: string[] };
