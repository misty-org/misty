import type { MutableRefObject } from "react";
import { Bell, BellRing, MessagesSquare, RotateCcw, Square, Trash2, X } from "lucide-react";
import {
  ActionBar,
  Badge,
  Button,
  CodeText,
  IconButton,
  ListRow,
  PaneLoading,
  RowGroupSection,
  RowTools,
  Surface,
  Text,
  ToolList,
  ToolRow,
} from "@misty-ui/desktop";
import { MistyMarkdown } from "@features/agents/runs/markdown/MistyMarkdown";
import { helperEnded, stepCount, type TurnHelper } from "@misty/agent-kit/turns/turnItems";
import { helperName } from "@misty/agent-kit/turns/turnBody";
import { useOpenHelper } from "@features/agents/conversations/view/openHelper";
import type {
  BackgroundCommandItem,
  BackgroundScheduledJobItem,
  BackgroundStopKind,
  BackgroundWakeItem,
  BackgroundWorkflowItem,
} from "@api/native/backgroundWork";
import {
  commandStatusBadge,
  formatScheduledTime,
  rowStates,
  stepStates,
  wakeLabel,
  type Task,
} from "./tasksPaneFormat";

export { backgroundWorkErrorText, type Task } from "./tasksPaneFormat";

export function TaskBody({ helper }: { helper: TurnHelper }) {
  const summary = helper.summary?.trim();
  if (!helper.steps.length && !summary)
    return helperEnded(helper.state) ? (
      <Text as="p" size="meta" tone="muted" wrap className="m-0 px-2 py-1.5">
        It reported nothing back.
      </Text>
    ) : (
      <PaneLoading inline label="Waiting for it" />
    );
  return (
    <div className="grid gap-2 px-1 pb-2">
      {helper.steps.length ? (
        <ToolList label="Steps">
          {helper.steps.map((step) => (
            <li key={step.id}>
              <ToolRow
                kind={step.kind}
                name={step.name}
                target={step.detail}
                state={stepStates[step.state]}
              />
            </li>
          ))}
        </ToolList>
      ) : null}
      {summary ? (
        <Text bare as="div" tone="default">
          <MistyMarkdown size="body">{summary}</MistyMarkdown>
        </Text>
      ) : null}
    </div>
  );
}

function CommandBody({ item }: { item: BackgroundCommandItem }) {
  const showCommand = Boolean(item.command && item.command.trim() !== item.label.trim());
  const output = item.outputTail.trim();
  return (
    <div className="grid gap-2 px-2 pb-2">
      {showCommand ? (
        <CodeText size="caption" tone="default">
          {item.command}
        </CodeText>
      ) : null}
      <Surface tone="page" radius="md" className="p-2">
        <CodeText size="caption" tone="muted" className="max-h-48 overflow-y-auto">
          {output || "No output captured yet."}
        </CodeText>
      </Surface>
    </div>
  );
}

function ScheduledJobBody({ job }: { job: BackgroundScheduledJobItem }) {
  const nextRun = formatScheduledTime(job.nextRunAtMs);
  return (
    <div className="grid gap-1.5 px-2 pb-2">
      <Text wrap size="meta" tone="default" className="m-0">
        {job.prompt || "No prompt recorded."}
      </Text>
      <Text size="caption" tone="muted">
        {nextRun
          ? `Cron ${job.cron}, next run ${nextRun}${job.timezone ? ` (${job.timezone})` : ""}`
          : `Cron ${job.cron}${job.timezone ? ` (${job.timezone})` : ""}`}
      </Text>
    </div>
  );
}

function WakeBody({ wake }: { wake: BackgroundWakeItem }) {
  return (
    <div className="grid gap-1 px-2 pb-2">
      <Text wrap size="meta" tone="default" className="m-0">
        {wake.facts || "Waiting for wake trigger."}
      </Text>
    </div>
  );
}

export function SubagentsSection({
  conversationId,
  scope,
  tasks,
  open,
  busyKey,
  hasSideChat,
  taskKey,
  returnTo,
  onToggle,
  onStop,
  onSideChat,
}: {
  conversationId: string;
  scope?: string;
  tasks: Task[];
  open: Set<string>;
  busyKey: string | null;
  hasSideChat: boolean;
  taskKey: (parentId: string, helper: TurnHelper) => string;
  returnTo: MutableRefObject<string | null>;
  onToggle: (key: string) => void;
  onStop: (kind: BackgroundStopKind, id: string) => void;
  onSideChat: (task: Task) => void;
}) {
  if (!tasks.length) return null;
  return (
    <RowGroupSection title="Subagents" count={tasks.length}>
      {tasks.map((task) => {
        const { helper, parentId, messageId } = task;
        const key = taskKey(parentId, helper);
        const ended = helperEnded(helper.state);
        const steps = stepCount(helper);
        const kindLabel = helper.kind === "task" ? "Background task" : "Subagent";
        return (
          <div key={key} className="contents">
            <ListRow
              ref={(row) => {
                if (row && returnTo.current === key) {
                  returnTo.current = null;
                  row.focus();
                }
              }}
              label={helperName(helper)}
              description={
                steps ? `${kindLabel}, ${steps === 1 ? "1 step" : `${steps} steps`}` : kindLabel
              }
              state={{ kind: rowStates[helper.state] }}
              aria-expanded={open.has(key)}
              onOpen={() => onToggle(key)}
              trailing={
                <RowTools reveal="always">
                  {!ended && task.stoppable ? (
                    <IconButton
                      label="Stop subagent"
                      variant="danger"
                      disabled={busyKey !== null}
                      onClick={() => onStop("subagent", helper.id)}
                    >
                      <Square />
                    </IconButton>
                  ) : null}
                  {ended && hasSideChat ? (
                    <IconButton label="Side chat" onClick={() => onSideChat(task)}>
                      <MessagesSquare />
                    </IconButton>
                  ) : null}
                </RowTools>
              }
            />
            {open.has(key) ? (
              <div className="grid gap-1.5">
                <div className="flex items-center gap-1.5 px-2">
                  {messageId ? (
                    <Button
                      variant="quiet"
                      size="sm"
                      onClick={() =>
                        useOpenHelper.getState().show({
                          conversationId,
                          messageId,
                          frame: scope,
                          runId: parentId,
                          helperId: helper.id,
                        })
                      }
                    >
                      Focus task
                    </Button>
                  ) : null}
                  {ended && hasSideChat ? (
                    <Button
                      variant="secondary"
                      size="sm"
                      icon={MessagesSquare}
                      onClick={() => onSideChat(task)}
                    >
                      Side chat
                    </Button>
                  ) : null}
                </div>
                <TaskBody helper={helper} />
              </div>
            ) : null}
          </div>
        );
      })}
    </RowGroupSection>
  );
}

export function CommandsMonitorsSection({
  commands,
  background,
  open,
  busyKey,
  onToggle,
  onStop,
  onRestart,
  onDelete,
  onToggleNotify,
}: {
  commands: BackgroundCommandItem[];
  background: number;
  open: Set<string>;
  busyKey: string | null;
  onToggle: (key: string) => void;
  onStop: (kind: BackgroundStopKind, id: string) => void;
  onRestart?: (item: BackgroundCommandItem) => void;
  onDelete?: (item: BackgroundCommandItem) => void;
  onToggleNotify?: (item: BackgroundCommandItem, field: "output" | "exit") => void;
}) {
  if (!commands.length && !background) return null;
  return (
    <RowGroupSection title="Commands and monitors" count={Math.max(commands.length, background)}>
      {commands.length > 0 ? (
        commands.map((cmd) => {
          const key = `cmd:${cmd.id}`;
          const statusBadge = commandStatusBadge(cmd.status);
          const metaParts = [cmd.kind === "monitor" ? "Monitor" : "Command"];
          if (cmd.pid) metaParts.push(`PID ${cmd.pid}`);
          if (cmd.notifyOnOutput) metaParts.push("Notify output");
          if (cmd.notifyOnExit) metaParts.push("Notify exit");
          return (
            <div key={key} className="contents">
              <ListRow
                label={cmd.label}
                description={metaParts.join(", ")}
                badge={<Badge tone={statusBadge.tone}>{statusBadge.label}</Badge>}
                state={{
                  kind:
                    cmd.status === "running"
                      ? "working"
                      : cmd.status === "failed"
                        ? "failed"
                        : "done",
                }}
                aria-expanded={open.has(key)}
                onOpen={() => onToggle(key)}
                trailing={
                  <RowTools reveal="always">
                    {onRestart && cmd.command ? (
                      <IconButton
                        label={cmd.status === "running" ? "Restart command" : "Start command"}
                        disabled={busyKey !== null}
                        onClick={() => onRestart(cmd)}
                      >
                        <RotateCcw />
                      </IconButton>
                    ) : null}
                    {cmd.stoppable ? (
                      <IconButton
                        label="Stop command"
                        variant="danger"
                        disabled={busyKey !== null}
                        onClick={() => onStop(cmd.kind, cmd.id)}
                      >
                        <Square />
                      </IconButton>
                    ) : null}
                    {onDelete ? (
                      <IconButton
                        label="Delete command"
                        disabled={busyKey !== null}
                        onClick={() => onDelete(cmd)}
                      >
                        <Trash2 />
                      </IconButton>
                    ) : null}
                  </RowTools>
                }
              />
              {open.has(key) ? (
                <div className="flex flex-col gap-1.5">
                  {onToggleNotify ? (
                    <ActionBar
                      label="Notifications"
                      size="sm"
                      className="px-2"
                      items={[
                        {
                          id: "output",
                          icon: cmd.notifyOnOutput ? BellRing : Bell,
                          label: cmd.notifyOnOutput ? "Notify on output: On" : "Notify on output",
                          variant: cmd.notifyOnOutput ? "secondary" : "quiet",
                          priority: 2,
                          onSelect: () => onToggleNotify(cmd, "output"),
                        },
                        {
                          id: "exit",
                          icon: cmd.notifyOnExit ? BellRing : Bell,
                          label: cmd.notifyOnExit ? "Notify on exit: On" : "Notify on exit",
                          variant: cmd.notifyOnExit ? "secondary" : "quiet",
                          priority: 1,
                          onSelect: () => onToggleNotify(cmd, "exit"),
                        },
                      ]}
                    />
                  ) : null}
                  <CommandBody item={cmd} />
                </div>
              ) : null}
            </div>
          );
        })
      ) : (
        <ListRow
          label={
            background === 1
              ? "1 background command running"
              : `${background} background commands running`
          }
          description="Started by the agent in this session"
          state={{ kind: "working" }}
        />
      )}
    </RowGroupSection>
  );
}

export function ScheduledAndWakesSection({
  scheduledJobs,
  wakes,
  open,
  busyKey,
  onToggle,
  onStop,
}: {
  scheduledJobs: BackgroundScheduledJobItem[];
  wakes: BackgroundWakeItem[];
  open: Set<string>;
  busyKey: string | null;
  onToggle: (key: string) => void;
  onStop: (kind: BackgroundStopKind, id: string) => void;
}) {
  if (!scheduledJobs.length && !wakes.length) return null;
  return (
    <RowGroupSection title="Scheduled jobs and wakes" count={scheduledJobs.length + wakes.length}>
      {scheduledJobs.map((job) => {
        const key = `job:${job.id}`;
        const nextRun = formatScheduledTime(job.nextRunAtMs);
        const desc = nextRun ? `Schedule ${job.cron}, next run ${nextRun}` : `Schedule ${job.cron}`;
        return (
          <div key={key} className="contents">
            <ListRow
              label={job.description || job.prompt || "Scheduled job"}
              description={desc}
              badge={<Badge tone="blue">{job.recurring ? "Recurring" : "One-shot"}</Badge>}
              state={{ kind: "waiting" }}
              aria-expanded={open.has(key)}
              onOpen={() => onToggle(key)}
              trailing={
                <RowTools reveal="always">
                  <IconButton
                    label="Cancel scheduled job"
                    variant="danger"
                    disabled={busyKey !== null}
                    onClick={() => onStop("scheduled_job", job.id)}
                  >
                    <Trash2 />
                  </IconButton>
                </RowTools>
              }
            />
            {open.has(key) ? <ScheduledJobBody job={job} /> : null}
          </div>
        );
      })}
      {wakes.map((wake) => {
        const key = `wake:${wake.id}`;
        return (
          <div key={key} className="contents">
            <ListRow
              label={wakeLabel(wake.kind)}
              description={wake.facts || "Pending wake event"}
              badge={<Badge tone="amber">{wake.state === "started" ? "Waking" : "Waiting"}</Badge>}
              state={{ kind: wake.state === "started" ? "working" : "waiting" }}
              aria-expanded={open.has(key)}
              onOpen={() => onToggle(key)}
              trailing={
                <RowTools reveal="always">
                  <IconButton
                    label="Cancel wake"
                    variant="danger"
                    disabled={busyKey !== null}
                    onClick={() => onStop("wake", wake.id)}
                  >
                    <X />
                  </IconButton>
                </RowTools>
              }
            />
            {open.has(key) ? <WakeBody wake={wake} /> : null}
          </div>
        );
      })}
    </RowGroupSection>
  );
}

export function WorkflowsSection({
  workflows,
  busyKey,
  onStop,
}: {
  workflows: BackgroundWorkflowItem[];
  busyKey: string | null;
  onStop: (kind: BackgroundStopKind, id: string) => void;
}) {
  if (!workflows.length) return null;
  return (
    <RowGroupSection title="Running workflows" count={workflows.length}>
      {workflows.map((wf) => {
        const startedAt = formatScheduledTime(wf.startedAtMs);
        const desc = startedAt
          ? `Triggered by ${wf.trigger}, started ${startedAt}`
          : `Triggered by ${wf.trigger}`;
        return (
          <ListRow
            key={`wf:${wf.id}`}
            label={wf.workflowName}
            description={desc}
            badge={<Badge tone="blue">Running</Badge>}
            state={{ kind: "working" }}
            trailing={
              <RowTools reveal="always">
                <IconButton
                  label="Stop workflow"
                  variant="danger"
                  disabled={busyKey !== null}
                  onClick={() => onStop("workflow", wf.id)}
                >
                  <Square />
                </IconButton>
              </RowTools>
            }
          />
        );
      })}
    </RowGroupSection>
  );
}
