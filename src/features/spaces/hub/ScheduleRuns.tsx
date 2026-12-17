// Adapted from Orca's automations/runs/AutomationRunsDashboardSurface
// and automation-run-actions.ts. Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useLayoutEffect, useRef } from "react";
import { linkedOwner, currentLinkedOwner } from "./linked_thread";
import { AutomationRunsDashboard, PaneLoading, type AutomationRunEntry } from "@misty/ui";
import { scheduleRunLabels, type AutomationSchedule, type ScheduleAttempt } from "./hub_automation";
import type { AutomationProps, useAutomationTargets } from "./use_automation";
import { scheduleRunInspection } from "./schedule_run_output";
import { useAutomationRuns } from "./use_automation_runs";

const outcomes: Record<
  ScheduleAttempt["status"],
  Pick<AutomationRunEntry, "outcome" | "explanation">
> = {
  failed: {
    outcome: "failed",
    explanation:
      "Misty couldn’t queue this request. Check the agent channel and computer before trying again.",
  },
  unavailable: {
    outcome: "unavailable",
    explanation: "The original thread is no longer available.",
  },
  blocked: {
    outcome: "failed",
    explanation: "The computer refused this request. Check which computer is allowed to run it.",
  },
  queued: {
    outcome: "active",
    explanation: "The request is waiting for a computer to pick it up.",
  },
  removed: { outcome: "stopped", explanation: "This request was removed from the queue." },
  stopped: { outcome: "stopped", explanation: "The agent was stopped before it finished." },
  canceled: {
    outcome: "stopped",
    explanation: "Tracking ended for this run. Open its thread to check the agent’s progress.",
  },
  running: { outcome: "active", explanation: "The agent is working on this request." },
  replied: {
    outcome: "reply",
    explanation: "The agent replied in the original thread.",
  },
  sent: { outcome: "active", explanation: "The request was sent. No reply is recorded yet." },
};

export function ScheduleRuns({
  tasks,
  channels,
  target,
  busy,
  revision,
  openThread,
  edit,
  toggle,
  runNow,
  stopTracking,
}: Pick<AutomationProps, "openThread" | "channels"> & {
  tasks: AutomationSchedule[];
  target: ReturnType<typeof useAutomationTargets>;
  busy: boolean;
  revision: number;
  edit(task: AutomationSchedule): void;
  toggle(task: AutomationSchedule): void;
  runNow(task: AutomationSchedule): void;
  stopTracking(task: AutomationSchedule, run: ScheduleAttempt, current: () => boolean): void;
}) {
  const dashboard = useAutomationRuns(tasks, revision);
  // Confirmation outlives the row. A refresh, account switch or permission
  // change must not leave a stale Stop action behind the dialog.
  const latest = useRef<{ dashboard: typeof dashboard; target: typeof target } | null>(null);
  useLayoutEffect(() => {
    latest.current = { dashboard, target };
    return () => {
      latest.current = null;
    };
  }, [dashboard, target]);
  if (!dashboard) return <PaneLoading label="Loading schedule runs" />;
  const rows = new Map(
    tasks.map((task) => {
      const device = target.hosts.find((host) => host.id === task.target_device_id);
      const channel = channels.find(
        (item) => item.id === task.channel_id && item.space_id === task.space_id,
      );
      const runnable = target.canQueue(task.channel_id, task.target_device_id);
      const writable = target.available.some((item) => item.id === task.channel_id);
      return [
        task.id,
        {
          channel,
          writable,
          name: task.name,
          agent: channel?.title || "Unavailable channel",
          computer: task.target_device_id
            ? device?.name || "Unavailable computer"
            : "Unassigned computer",
          current: {
            expression: task.schedule,
            enabled: task.enabled,
            next: task.next_run_at,
            offline: device?.online === false,
            prompt: task.message,
          },
          onEdit: () => edit(task),
          onToggle: writable && (task.enabled || runnable) ? () => toggle(task) : undefined,
          onRerun: runnable && channel?.audience === "single" ? () => runNow(task) : undefined,
        },
      ] as const;
    }),
  );
  return (
    <AutomationRunsDashboard
      onLoadMore={dashboard.loadMore}
      loadingMore={dashboard.loadingMore}
      now={dashboard.now}
      failures={dashboard.failures.map((task) => task.name)}
      busy={busy}
      entries={dashboard.entries.map(({ key, task, run, at }) => {
        const thread = run.thread_id;
        const { channel, writable, ...details } = rows.get(task.id)!;
        const inspection = scheduleRunInspection(task, run, channel);
        // Tracking belongs to the schedule owner. Reading stored messages
        // still requires the independent private-thread checks above.
        const owner = linkedOwner(task.created_by, task.space_id);
        const eligible = run.status === "running" && !!run.thread_id && writable;
        const current = () => {
          const live = latest.current;
          return (
            currentLinkedOwner(owner) &&
            !!live?.target.available.some(
              (item) => item.id === task.channel_id && item.space_id === task.space_id,
            ) &&
            !!live.dashboard?.entries.some(
              (row) =>
                row.key === key &&
                row.task.created_by === owner.account &&
                row.task.space_id === owner.spaceId &&
                row.run.channel_id === run.channel_id &&
                row.run.thread_id === thread &&
                row.run.attempted_at === run.attempted_at &&
                row.run.status === "running",
            )
          );
        };
        return {
          ...details,
          inspection,
          onStopTracking:
            eligible && currentLinkedOwner(owner)
              ? () => stopTracking(task, run, current)
              : undefined,
          ...outcomes[run.status],
          id: key,
          at,
          automatic: run.automatic,
          result: scheduleRunLabels[run.status],
          onOpen:
            thread && run.status !== "unavailable" && run.status !== "failed"
              ? () => openThread(task.channel_id, thread)
              : undefined,
        };
      })}
    />
  );
}
