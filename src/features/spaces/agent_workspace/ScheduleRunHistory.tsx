import { useState } from "react";
import { AutomationRunHistory } from "@misty/ui";
import { scheduleRunLabels, type AutomationSchedule } from "./hub_automation";
import { scheduleRunInspection } from "./schedule_run_output";
import { useAutomationRuns } from "./use_automation_runs";
import type { AutomationProps } from "./use_automation";

export function ScheduleRunHistory({
  task,
  agentChannel,
  openThread,
}: {
  task: AutomationSchedule;
  agentChannel: AutomationProps["channels"][number] | undefined;
  openThread: AutomationProps["openThread"];
}) {
  const [expanded, setExpanded] = useState(false);
  const [revision, setRevision] = useState(0);
  const result = useAutomationRuns(expanded ? [task] : [], revision);
  return (
    <AutomationRunHistory
      expanded={expanded}
      onToggle={() => {
        setRevision((n) => n + 1);
        setExpanded(!expanded);
      }}
      onRefresh={() => setRevision((n) => n + 1)}
      onLoadMore={result?.loadMore}
      loadingMore={result?.loadingMore}
      error={
        result?.failures.length
          ? "Run history is unavailable. Refresh the schedule and try again."
          : undefined
      }
      runs={result?.entries.map(({ run }) => {
        const thread = run.thread_id;
        return {
          id: run.id,
          inspection: scheduleRunInspection(task, run, agentChannel),
          at: run.attempted_at,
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
