import { AlertTriangle, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  CodeBlock,
  DiffView,
  Disclosure,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  Surface,
  Text,
  type SelectOption,
} from "@misty/ui";
import type {
  BotAutomationRecord,
  BotAutomationRunRecord,
} from "@misty/work/bots/bot_automation_types";
import {
  isWaitingLate,
  needsScriptApproval,
  pausedByFailures,
} from "@misty/work/bots/automation_state";
import { whenText } from "@misty/work/bots/schedule_times";
import type { ReachableDeviceOption } from "@misty/work/devices/device_picker";

export function BotAutomationCard({
  automation,
  deviceName,
  computerOptions,
  eligibleDevices,
  runs,
  busyKey,
  onToggleEnabled,
  onApproveScript,
  onChangeDevice,
  onRunNow,
  onDelete,
  onLoadHistory,
}: {
  automation: BotAutomationRecord;
  deviceName: string;
  computerOptions: readonly SelectOption[];
  eligibleDevices: readonly ReachableDeviceOption[];
  runs: readonly BotAutomationRunRecord[];
  busyKey: string | null;
  onToggleEnabled: (enabled: boolean) => void;
  onApproveScript: () => void;
  onChangeDevice: (deviceId: string) => void;
  onRunNow: (overrideDeviceId?: string) => void;
  onDelete: () => void;
  onLoadHistory: () => void;
}) {
  const autoDisabled = pausedByFailures(automation);
  const waiting = isWaitingLate(automation);
  const scriptPending = needsScriptApproval(automation);
  const hasScriptDiff = Boolean(
    scriptPending && automation.pending_script_text && automation.script_text,
  );

  return (
    <Surface
      tone="faint"
      edge="hairline"
      state={autoDisabled || waiting || scriptPending ? "waiting" : undefined}
      radius="xl"
      data-testid={`bot-automation-card-${automation.id}`}
      className="flex flex-col gap-2.5 p-3"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 flex-col gap-0.5">
          <Text size="control" weight="semibold" tone="bright">
            {automation.name}
          </Text>
          <Text size="caption" tone="muted">
            {`${whenText(automation.cron_expr)} on ${deviceName}`}
          </Text>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {automation.quiet_streak > 0 ? (
            <Badge variant="outline">{`Quiet ${automation.quiet_streak}`}</Badge>
          ) : null}
          <Badge
            tone={automation.enabled ? "green" : undefined}
            variant={automation.enabled ? undefined : "outline"}
          >
            {automation.enabled ? "Active" : "Paused"}
          </Badge>
        </div>
      </div>

      {autoDisabled ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          data-testid={`automation-disabled-banner-${automation.id}`}
          className="flex items-center justify-between gap-2 p-2.5"
        >
          <div className="flex min-w-0 items-center gap-2">
            <AlertTriangle aria-hidden="true" />
            <Text size="caption" tone="waiting" wrap>
              Paused after 5 consecutive failures.
            </Text>
          </div>
          <Button size="sm" variant="secondary" onClick={() => onToggleEnabled(true)}>
            Re-enable
          </Button>
        </Surface>
      ) : null}

      {waiting && automation.late_after ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          data-testid={`automation-waiting-banner-${automation.id}`}
          className="flex flex-col gap-2 p-2.5"
        >
          <Text size="caption" tone="waiting" wrap>
            {`Waiting for ${deviceName} since ${new Date(automation.late_after).toLocaleTimeString()}`}
          </Text>
          <div className="flex items-center justify-between gap-2">
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <Button size="sm" variant="secondary">
                  Change device
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start" width="sm" data-misty-layer-portal>
                {computerOptions.map((opt) => (
                  <MenuItem
                    key={opt.value}
                    label={opt.label}
                    onSelect={() => onChangeDevice(opt.value)}
                  />
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
            {eligibleDevices.length > 0 ? (
              <DropdownMenu modal={false}>
                <DropdownMenuTrigger asChild>
                  <Button size="sm" variant="primary">
                    Run now on...
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" width="sm" data-misty-layer-portal>
                  {eligibleDevices.map((opt) => (
                    <MenuItem
                      key={opt.device.device_id}
                      label={opt.device.name || opt.device.device_id}
                      onSelect={() => onRunNow(opt.device.device_id)}
                    />
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
          </div>
        </Surface>
      ) : null}

      {scriptPending ? (
        <Surface
          tone="card"
          edge="hairline"
          state="waiting"
          radius="lg"
          data-testid={`automation-script-approval-${automation.id}`}
          className="flex flex-col gap-2 p-2.5"
        >
          <Text size="meta" weight="medium" tone="waiting" wrap>
            Owner signature required before this script runs (applies even in Bypass mode).
          </Text>
          {hasScriptDiff ? (
            <DiffView
              input={{
                path: "automation_script.sh",
                before: automation.script_text,
                after: automation.pending_script_text,
              }}
            />
          ) : (
            <CodeBlock
              code={automation.pending_script_text || automation.script_text}
              language="bash"
            />
          )}
          <div className="flex items-center justify-end">
            <Button
              size="sm"
              variant="primary"
              disabled={busyKey === `approve:${automation.id}`}
              onClick={onApproveScript}
            >
              Approve script
            </Button>
          </div>
        </Surface>
      ) : null}

      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <IconButton size="sm" label="Delete automation" onClick={onDelete}>
            <Trash2 />
          </IconButton>
          <Button size="sm" variant="quiet" onClick={() => onToggleEnabled(!automation.enabled)}>
            {automation.enabled ? "Pause" : "Enable"}
          </Button>
        </div>
        <Button
          size="sm"
          variant="secondary"
          disabled={busyKey === `run:${automation.id}` || scriptPending}
          onClick={() => onRunNow()}
        >
          Run now
        </Button>
      </div>

      <Disclosure
        title="Recent runs"
        kind="row"
        onOpenChange={(isOpen) => {
          if (isOpen) onLoadHistory();
        }}
      >
        {runs.length === 0 ? (
          <Text size="caption" tone="muted">
            No runs recorded yet.
          </Text>
        ) : (
          <div className="flex flex-col gap-1.5">
            {runs.map((run) => (
              <div key={run.id} className="flex items-center justify-between gap-2">
                <Text size="caption" tone="muted">
                  {new Date(run.started_at).toLocaleString()}
                </Text>
                <Badge
                  tone={
                    run.state === "completed" || run.state === "quiet"
                      ? "green"
                      : run.state === "failed"
                        ? "red"
                        : run.state === "running"
                          ? "blue"
                          : undefined
                  }
                >
                  {run.state.replace(/_/g, " ")}
                </Badge>
              </div>
            ))}
          </div>
        )}
      </Disclosure>
    </Surface>
  );
}
