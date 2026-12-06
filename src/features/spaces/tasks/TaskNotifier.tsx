import { invoke } from "@tauri-apps/api/core";
import { useEffect } from "react";
import { notify, taskStatusName } from "@misty/ui";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { dueReminderDays, useTaskNotices } from "@/shared/lib/task_notices";
import type { SpaceEvent } from "@/features/spaces/api/dto/core";
import { spaceTaskEvent } from "@/features/spaces/list/apply_realtime_event";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { wakeAgentThread } from "@/features/agents";
import { tasksAPI } from "./tasks_api";
import { spaceTasksPath } from "./tasks_route";
import type { SpaceTask, TaskComment } from "./task_types";

type Known = { assignee: string; status: string };

const known = new Map<string, Known>();
const seenEvents = new Set<number>();
const remindedKey = "misty.tasks.reminded";

function reminded(): Record<string, string> {
  try {
    return JSON.parse(window.localStorage.getItem(remindedKey) ?? "{}") as Record<string, string>;
  } catch {
    return {};
  }
}

function markReminded(taskId: string, day: string) {
  try {
    const next = { ...reminded(), [taskId]: day };
    const recent = Object.fromEntries(Object.entries(next).slice(-500));
    window.localStorage.setItem(remindedKey, JSON.stringify(recent));
  } catch {
    return;
  }
}

function today() {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
}

function daysAhead(days: number) {
  const next = new Date();
  next.setDate(next.getDate() + days);
  return `${next.getFullYear()}-${String(next.getMonth() + 1).padStart(2, "0")}-${String(next.getDate()).padStart(2, "0")}`;
}

function dueIn(day: string, today: string) {
  const [a, b] = [new Date(`${day}T00:00:00`), new Date(`${today}T00:00:00`)];
  return Math.round((a.getTime() - b.getTime()) / 86_400_000);
}

const prefs = () => useTaskNotices.getState().value;

function nameOf(spaceId: string, userId: string | undefined) {
  if (!userId) return "Someone";
  return (
    useSpacesStore.getState().membersBySpace[spaceId]?.find((member) => member.user_id === userId)
      ?.name ?? "Someone"
  );
}

function myName(spaceId: string, accountId: string) {
  return useSpacesStore
    .getState()
    .membersBySpace[spaceId]?.find((member) => member.user_id === accountId)?.name;
}

function tell(spaceId: string, id: string, title: string, body: string) {
  const prefs = useMessageNotices.getState().value;
  if (prefs.spaces === "off" || noticesMuted(prefs, spaceId)) return;
  if (document.hasFocus() || !hasTauriInternals()) {
    notify({ message: `${title}: ${body}` });
    return;
  }
  void invoke("chat_message_notify", {
    messageId: `task:${id}`,
    title,
    body,
    route: spaceTasksPath(spaceId),
  }).catch(() => undefined);
}

function onTask(event: SpaceEvent, accountId: string) {
  const task = event.payload.task as SpaceTask | undefined;
  if (!task) return;
  const before = known.get(task.id);
  known.set(task.id, { assignee: task.assignee_user_id ?? "", status: task.status });
  if (event.actor_user_id === accountId) return;
  const who = nameOf(event.space_id, event.actor_user_id);
  const mine = task.assignee_user_id === accountId;
  if (event.type === "task.created" && mine) {
    if (!prefs().assigned) return;
    tell(event.space_id, `${task.id}:assigned`, `${who} gave you ${task.key}`, task.title);
    return;
  }
  if (event.type !== "task.updated") return;
  if (mine && (!before || before.assignee !== accountId)) {
    if (!prefs().assigned) return;
    tell(
      event.space_id,
      `${task.id}:assigned:${event.id}`,
      `${who} gave you ${task.key}`,
      task.title,
    );
  } else if (mine && before && before.status !== task.status) {
    if (!prefs().status) return;
    tell(
      event.space_id,
      `${task.id}:status:${event.id}`,
      `${who} moved ${task.key} to ${taskStatusName(task.status)}`,
      task.title,
    );
  }
}

function onComment(event: SpaceEvent, accountId: string) {
  if (event.type !== "task_comment.created" || event.actor_user_id === accountId) return;
  const comment = event.payload.comment as TaskComment | undefined;
  const taskId = String(event.payload.task_id ?? "");
  if (!comment || !taskId) return;
  const who = nameOf(event.space_id, event.actor_user_id);
  const me = myName(event.space_id, accountId);
  const mentioned = Boolean(
    me && new RegExp(`@${me.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\b`, "i").test(comment.body),
  );
  const body = comment.body.replace(/\s+/g, " ").slice(0, 160);
  if (mentioned) {
    if (prefs().mentions)
      tell(event.space_id, `comment:${comment.id}`, `${who} mentioned you on a task`, body);
  } else if (known.get(taskId)?.assignee === accountId && prefs().comments)
    tell(event.space_id, `comment:${comment.id}`, `${who} commented on your task`, body);
}

async function remind(accountId: string) {
  const spaces = useSpacesStore.getState().spaces;
  const day = today();
  const ahead = dueReminderDays(prefs().due);
  if (ahead < 0) return;
  const soon = daysAhead(ahead);
  const done = reminded();
  for (const space of spaces) {
    let tasks: SpaceTask[];
    try {
      tasks = (await tasksAPI.openTasks(space.id)).tasks;
    } catch {
      continue;
    }
    for (const task of tasks) {
      known.set(task.id, { assignee: task.assignee_user_id ?? "", status: task.status });
      if (task.assignee_user_id !== accountId || !task.due_on || done[task.id] === day) continue;
      if (task.due_on < day) {
        markReminded(task.id, day);
        tell(space.id, `${task.id}:overdue:${day}`, `${task.key} is overdue`, task.title);
      } else if (task.due_on <= soon) {
        markReminded(task.id, day);
        const left = dueIn(task.due_on, day);
        tell(
          space.id,
          `${task.id}:due:${day}`,
          `${task.key} is due ${left === 0 ? "today" : left === 1 ? "tomorrow" : `in ${left} days`}`,
          task.title,
        );
      }
    }
  }
}

function onWake(event: SpaceEvent, accountId: string) {
  const agentId = typeof event.payload.to_agent_id === "string" ? event.payload.to_agent_id : "";
  const projectId = typeof event.payload.project_id === "string" ? event.payload.project_id : "";
  const messageId = typeof event.payload.id === "number" ? event.payload.id : 0;
  if (!agentId || !projectId || !messageId || event.payload.owner_user_id !== accountId) return;
  void wakeAgentThread({ agentId, projectId, messageId }).catch(() => undefined);
}

export function TaskNotifier({ accountId }: { accountId: string }) {
  useEffect(() => {
    const listen = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (!event || seenEvents.has(event.id)) return;
      seenEvents.add(event.id);
      if (seenEvents.size > 2000) seenEvents.delete(seenEvents.values().next().value as number);
      if (event.type.startsWith("task.")) onTask(event, accountId);
      else if (event.type.startsWith("task_comment.")) onComment(event, accountId);
      else if (event.type === "project.mail_wake") onWake(event, accountId);
    };
    window.addEventListener(spaceTaskEvent, listen);
    return () => window.removeEventListener(spaceTaskEvent, listen);
  }, [accountId]);

  useEffect(() => {
    let last = "";
    const check = () => {
      const day = today();
      if (day === last) return;
      last = day;
      void remind(accountId);
    };
    const first = window.setTimeout(check, 5_000);
    window.addEventListener("focus", check);
    return () => {
      window.clearTimeout(first);
      window.removeEventListener("focus", check);
    };
  }, [accountId]);
  return null;
}
