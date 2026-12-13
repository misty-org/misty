import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import type { SpaceHubMessage } from "./hub_api";

export type HubTaskState =
  | "started"
  | "queued"
  | "waiting"
  | "done"
  | "failed"
  | "stopped"
  | "limited";

export interface HubTaskItem {
  taskId: string;
  channelId: string;
  channelName: string;
  threadId: string;
  threadTitle: string;
  requestedBy: string;
  requesterUserId?: string | null;
  deviceLabel?: string;
  state: HubTaskState;
  createdAt: string;
}

/**
 * Merges started tasks and completion reports from the Hub's shared history.
 * Preserves every task from every requester without overwriting concurrent orders.
 */
export function collectHubTasks(messages: readonly SpaceHubMessage[]): HubTaskItem[] {
  const byId = new Map<string, HubTaskItem>();

  for (const msg of messages) {
    const tasks = msg.meta?.tasks;
    if (Array.isArray(tasks)) {
      for (const task of tasks) {
        byId.set(task.taskId, {
          taskId: task.taskId,
          channelId: task.channelId,
          channelName: task.channelName || "channel",
          threadId: task.threadId,
          threadTitle: task.threadTitle || "Thread",
          requestedBy: task.requestedBy || msg.sender_name || "Someone",
          requesterUserId:
            task.requestedByUserId ?? msg.sender_user_id ?? msg.run_by_user_id ?? null,
          deviceLabel: task.device ? `${task.device.owner}'s ${task.device.name}` : undefined,
          state: task.status,
          createdAt: msg.created_at,
        });
      }
    }
    const report = msg.meta?.report;
    if (report) {
      const existing = byId.get(report.taskId);
      if (existing) {
        existing.state = report.outcome;
      } else {
        byId.set(report.taskId, {
          taskId: report.taskId,
          channelId: report.channelId,
          channelName: "channel",
          threadId: report.threadId,
          threadTitle: "Thread",
          requestedBy: report.requestedBy || "Someone",
          state: report.outcome,
          createdAt: msg.created_at,
        });
      }
    }
  }

  return [...byId.values()].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}

export function canStopHubTask(
  task: HubTaskItem,
  myUserId: string,
  myName: string,
  hostedThreadIds: ReadonlySet<string>,
): boolean {
  if (task.state === "done" || task.state === "failed" || task.state === "stopped" || task.state === "limited") {
    return false;
  }
  if (hostedThreadIds.has(task.threadId)) return true;
  if (task.requesterUserId && myUserId && task.requesterUserId === myUserId) return true;
  if (task.requestedBy && myName && task.requestedBy === myName) return true;
  return false;
}

const THIRTY_DAYS_MS = 30 * 24 * 60 * 60 * 1000;

export function findIdleHubChannels(
  conversations: readonly Pick<
    SpaceConversation,
    "id" | "title" | "kind" | "archived_at" | "updated_at" | "created_at"
  >[],
  nowMs = Date.now(),
): Array<{ id: string; title: string; idleDays: number }> {
  const out: Array<{ id: string; title: string; idleDays: number }> = [];
  for (const c of conversations) {
    if (c.kind !== "agent" || c.archived_at) continue;
    const stamp = Date.parse(c.updated_at || c.created_at || "");
    if (!Number.isFinite(stamp)) continue;
    const ageMs = nowMs - stamp;
    if (ageMs >= THIRTY_DAYS_MS) {
      out.push({
        id: c.id,
        title: c.title,
        idleDays: Math.floor(ageMs / (24 * 60 * 60 * 1000)),
      });
    }
  }
  return out;
}
