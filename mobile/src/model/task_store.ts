import { taskPriorityName, taskStatusName } from "@misty/ui-native";
import { create } from "zustand";
import { plainDay } from "@/tasks/due";
import { me, useChats } from "./chat_store";
import * as sample from "./task_sample";
import type { Label, Project, Task, TaskChange, TaskComment, TaskEvent, TaskEventPart, TaskFields, TaskFilter, TaskGrouping, TaskRelation } from "./task_types";

/** The person's own tasks in every Space, everyone's, or one project's by its ID. */
export type TaskScope = "mine" | "all" | (string & {});

export const noFilter: TaskFilter = { priorities: [], labelIds: [], assigneeIds: [] };

type Store = {
  projects: Project[];
  labels: Label[];
  tasks: Task[];
  comments: TaskComment[];
  events: TaskEvent[];
  relations: TaskRelation[];
  scope: TaskScope;
  groupBy: TaskGrouping;
  filter: TaskFilter;
  show: (scope: TaskScope) => void;
  setGroupBy: (groupBy: TaskGrouping) => void;
  setFilter: (filter: TaskFilter) => void;
  add: (task: TaskFields & { title: string; description?: string; parentId?: string }) => string;
  update: (id: string, change: TaskChange) => void;
  comment: (taskId: string, text: string) => void;
  editComment: (id: string, text: string) => void;
  removeComment: (id: string) => void;
};

let made = 0;
const newId = () => `local-task-${++made}`;

type Said = TaskEventPart & { text: string };

/** What a change says in a task's activity, one line for each thing changed. */
function wordsFor(task: Task, change: TaskChange, { projects, labels }: Pick<Store, "projects" | "labels">): Said[] {
  const said: Said[] = [];
  const has = (key: keyof TaskChange) => key in change && change[key] !== task[key];
  if (has("title")) said.push({ kind: "title", text: `renamed it from “${task.title}” to “${change.title}”` });
  if (has("description")) said.push({ kind: "description", text: "changed the description" });
  if (has("status")) said.push({ kind: "status", to: change.status!, text: `moved it to ${taskStatusName(change.status!)}` });
  if (has("priority")) said.push({ kind: "priority", to: change.priority!, text: `set the priority to ${taskPriorityName(change.priority!)}` });
  if (has("assigneeId")) {
    const name = useChats.getState().people.find((person) => person.id === change.assigneeId)?.name;
    said.push({ kind: "assignee", text: !name ? "took it off whoever had it" : change.assigneeId === me ? "took it on" : `gave it to ${name}` });
  }
  if (has("labelIds")) {
    const names = labels.filter((label) => change.labelIds?.includes(label.id)).map((label) => label.name);
    said.push({ kind: "labels", text: names.length ? `labeled it ${names.join(", ")}` : "took its labels off" });
  }
  if (has("startOn")) said.push({ kind: "start", text: change.startOn ? `set it to start ${plainDay(change.startOn)}` : "took its start date off" });
  if (has("dueOn")) said.push({ kind: "due", text: change.dueOn ? `set it due ${plainDay(change.dueOn)}` : "took its due date off" });
  if (has("projectId")) said.push({ kind: "project", text: `moved it to ${projects.find((project) => project.id === change.projectId)?.name}` });
  if (has("archived")) said.push({ kind: "archived", text: change.archived ? "archived it" : "brought it back" });
  return said;
}

/** The events with the task's last one dropped when it says the same again, such as ticking a second box. */
function withoutRepeat({ events, comments }: Pick<Store, "events" | "comments">, taskId: string, said: Said[]) {
  const last = events.findLast((event) => event.taskId === taskId);
  const answered = last && comments.some((comment) => comment.taskId === taskId && comment.at > last.at);
  const repeats = last?.actorId === me && said.length === 1 && last.text === said[0]?.text && !answered;
  return repeats ? events.filter((event) => event !== last) : events;
}

/** Everything Tasks reads. It holds sample data until the real client replaces it. */
export const useTasks = create<Store>((set, get) => {
  const nextNumber = (projectId: string) =>
    Math.max(0, ...get().tasks.filter((task) => task.projectId === projectId).map((task) => task.number)) + 1;
  const eventsOf = (taskId: string, said: Said[]): TaskEvent[] =>
    said.map((item) => ({ ...item, id: newId(), taskId, actorId: me, at: Date.now() }));
  return {
    projects: sample.projects,
    labels: sample.labels,
    tasks: sample.tasks,
    comments: sample.comments,
    events: sample.events,
    relations: sample.relations,
    scope: "mine",
    groupBy: "status",
    filter: noFilter,
    show: (scope) => set({ scope, filter: noFilter }),
    setGroupBy: (groupBy) => set({ groupBy }),
    setFilter: (filter) => set({ filter }),
    add: (input) => {
      const id = newId();
      const task: Task = { description: "", ...input, id, number: nextNumber(input.projectId) };
      set((state) => ({ tasks: [task, ...state.tasks], events: [...state.events, ...eventsOf(id, [{ kind: "created", text: "made this" }])] }));
      return id;
    },
    update: (id, change) => {
      const task = get().tasks.find((item) => item.id === id);
      if (!task) return;
      const said = wordsFor(task, change, get());
      if (!said.length) return;
      // A task takes the next number in the project it moves to, since its key names the project.
      const moved = change.projectId && change.projectId !== task.projectId ? { number: nextNumber(change.projectId) } : {};
      set((state) => ({
        tasks: state.tasks.map((item) => (item.id === id ? { ...item, ...change, ...moved } : item)),
        events: [...withoutRepeat(state, id, said), ...eventsOf(id, said)],
      }));
    },
    comment: (taskId, text) =>
      set((state) => ({ comments: [...state.comments, { id: newId(), taskId, authorId: me, at: Date.now(), text }] })),
    editComment: (id, text) =>
      set((state) => ({
        comments: state.comments.map((item) => (item.id === id && item.text !== text ? { ...item, text, edited: true } : item)),
      })),
    removeComment: (id) => set((state) => ({ comments: state.comments.filter((item) => item.id !== id) })),
  };
});

export const isOpen = (task: Task) => task.status !== "done" && task.status !== "canceled";

/** A task's short name, such as STO-41. */
export const taskKey = (task: Task, projects: readonly Project[]) =>
  `${projects.find((project) => project.id === task.projectId)?.key ?? "?"}-${task.number}`;

export const inScope = (task: Task, scope: TaskScope) =>
  scope === "all" || (scope === "mine" ? task.assigneeId === me : task.projectId === scope);

/** What an agent is told when a task is handed to it. */
export function taskPrompt(task: Task, projects: readonly Project[]) {
  const key = taskKey(task, projects);
  const place = projects.find((project) => project.id === task.projectId)?.name;
  const about = task.description.trim() ? `\n\n${task.description.trim()}` : "";
  return (
    `Work on ${key}: ${task.title}${place ? ` in ${place}` : ""}.${about}\n\n` +
    `Read it in full with task_get ${key}, and keep it current: set its status with task_update as you go, ` +
    `and comment on the task with what you did.`
  );
}
