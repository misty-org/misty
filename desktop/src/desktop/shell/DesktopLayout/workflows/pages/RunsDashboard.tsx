import { useMemo, useState } from "react";
import {
  Badge,
  ChoiceGroup,
  cn,
  ListRow,
  RowGroupSection,
  Surface,
  Text,
  Tooltip,
} from "@misty-ui/desktop";
import { BotResultsDashboard } from "@/desktop/shell/DesktopLayout/bots/BotResultsDashboard";
import { atText, runState, tookText } from "@/desktop/shell/DesktopLayout/workflows/runWords";
import type { Run } from "@/desktop/shell/DesktopLayout/workflows/workflowHost";
import { openChat } from "@/desktop/shell/DesktopLayout/workflows/workflowPaths";

const parts = [
  { key: "done", label: "Done", fill: "bg-tone-green" },
  { key: "failed", label: "Failed", fill: "bg-tone-red" },
  { key: "other", label: "Stopped or going", fill: "bg-[var(--workbench-section-divider)]" },
] as const;

const count = (runs: readonly Run[]) => ({
  done: runs.filter(({ status }) => status === "done").length,
  failed: runs.filter(({ status }) => status === "failed").length,
  other: runs.filter(({ status }) => status !== "done" && status !== "failed").length,
});

const share = (runs: readonly Run[]) => {
  const { done, failed } = count(runs);
  return done + failed ? `${Math.round((done / (done + failed)) * 100)}%` : "None yet";
};

const usual = (runs: readonly Run[]) => {
  const took = runs
    .filter((run) => run.endedAt)
    .map((run) => run.endedAt! - run.startedAt)
    .sort((a, b) => a - b);
  return took.length ? tookText(0, took[Math.floor(took.length / 2)]) : "None yet";
};

function byDay(runs: readonly Run[], days: number) {
  const hourly = days === 1;
  const starts: Date[] = [];
  const now = new Date();
  for (let back = (hourly ? 24 : days) - 1; back >= 0; back -= 1)
    starts.push(
      hourly
        ? new Date(now.getFullYear(), now.getMonth(), now.getDate(), now.getHours() - back)
        : new Date(now.getFullYear(), now.getMonth(), now.getDate() - back),
    );
  return starts.map((start, index) => {
    const end = starts[index + 1]?.getTime() ?? Infinity;
    const own = runs.filter((run) => run.startedAt >= start.getTime() && run.startedAt < end);
    const label = hourly
      ? start.toLocaleTimeString(undefined, { hour: "numeric" })
      : start.toLocaleDateString(undefined, { month: "short", day: "numeric" });
    return { label, total: own.length, ...count(own) };
  });
}

/** How the runs of the last while went, over time and for each workflow. */
export function RunsDashboard({
  runs,
  days,
  onWorkflow,
}: {
  runs: readonly Run[];
  days: number;
  onWorkflow(id: string): void;
}) {
  const [scope, setScope] = useState<"workflows" | "bots">("workflows");
  const columns = useMemo(() => byDay(runs, days), [runs, days]);
  const most = Math.max(1, ...columns.map(({ total }) => total));
  const workflows = [...new Map(runs.map((run) => [run.workflowId, run.workflowName]))]
    .map(([id, name]) => ({ id, name, own: runs.filter((run) => run.workflowId === id) }))
    .sort((a, b) => b.own.length - a.own.length);
  const chats = runs.filter((run) => run.chats.length).slice(0, 10);
  const figures = [
    { label: "Runs", value: runs.length.toLocaleString() },
    { label: "Went well", value: share(runs) },
    { label: "Usual time", value: usual(runs) },
  ];
  return (
    <div className="misty-scrollbar-rounded flex h-full flex-col gap-6 overflow-y-auto p-4">
      <div className="flex items-center justify-between gap-2">
        <ChoiceGroup<"workflows" | "bots">
          label="Dashboard section"
          size="sm"
          value={scope}
          onChange={setScope}
          options={[
            { value: "workflows", label: "Workflow runs" },
            { value: "bots", label: "Bot results" },
          ]}
        />
      </div>
      {scope === "bots" ? (
        <BotResultsDashboard embedded />
      ) : (
        <>
          <div className="grid grid-cols-3 gap-3">
            {figures.map(({ label, value }) => (
              <Surface key={label} tone="faint" radius="lg" className="flex flex-col gap-1 p-4">
                <Text size="meta" tone="muted">
                  {label}
                </Text>
                <Text size="title" className="tabular-nums">
                  {value}
                </Text>
              </Surface>
            ))}
          </div>
          <figure aria-label="Runs over time" className="flex flex-col gap-2">
            <figcaption className="flex items-center gap-4">
              <Text size="control" weight="medium" className="flex-1">
                Runs over time
              </Text>
              {parts.map(({ key, label, fill }) => (
                <span key={key} className="flex items-center gap-1.5">
                  <span aria-hidden="true" className={cn("size-2 rounded-xs", fill)} />
                  <Text size="caption" tone="muted">
                    {label}
                  </Text>
                </span>
              ))}
            </figcaption>
            <div className="flex h-44 items-end gap-1 border-b">
              {columns.map((column) => (
                <Tooltip
                  key={column.label}
                  content={`${column.label}: ${column.done} done, ${column.failed} failed, ${column.other} other`}
                >
                  <div
                    aria-label={`${column.label}: ${column.total} runs`}
                    className="flex h-full min-w-0 flex-1 flex-col justify-end gap-px"
                  >
                    {parts
                      .filter(({ key }) => column[key])
                      .toReversed()
                      .map(({ key, fill }) => (
                        <span
                          key={key}
                          className={cn("block w-full rounded-xs", fill)}
                          style={{ height: `${(column[key] / most) * 100}%` }}
                        />
                      ))}
                  </div>
                </Tooltip>
              ))}
            </div>
            <div className="flex justify-between">
              <Text size="caption" tone="muted">
                {columns[0]?.label}
              </Text>
              <Text size="caption" tone="muted">
                {columns.at(-1)?.label}
              </Text>
            </div>
          </figure>
          <RowGroupSection title="Workflows" count={workflows.length || undefined}>
            {workflows.map(({ id, name, own }) => (
              <ListRow
                key={id}
                label={name}
                onOpen={() => onWorkflow(id)}
                trailing={
                  <Text size="meta" tone="muted" className="tabular-nums">
                    {own.length === 1 ? "1 run" : `${own.length} runs`}, {share(own)} went well
                  </Text>
                }
              />
            ))}
          </RowGroupSection>
          {chats.length ? (
            <RowGroupSection title="Newest chats">
              {chats.map((run) => (
                <ListRow
                  key={run.id}
                  label={run.event ?? run.workflowName}
                  description={`${run.workflowName}, ${atText(run.startedAt)}`}
                  onOpen={() => openChat(run.chats.at(-1)!)}
                  trailing={<Badge tone={runState(run).tone}>{runState(run).words}</Badge>}
                />
              ))}
            </RowGroupSection>
          ) : null}
        </>
      )}
    </div>
  );
}
