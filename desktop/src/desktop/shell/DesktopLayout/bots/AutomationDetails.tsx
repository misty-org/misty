import { useEffect, useMemo, useState } from "react";
import {
  AutomationTimeEditor,
  Badge,
  BotIcon,
  Button,
  CodeBlock,
  DiffView,
  Field,
  ListRow,
  RowGroupSection,
  Text,
  notify,
  type AutomationScheduleValue,
} from "@misty/ui";
import { needsScriptApproval } from "@misty/work/bots/automation_state";
import {
  automationRunWords,
  type BotAutomationRecord,
  type BotAutomationRunRecord,
} from "@misty/work/bots/bot_automation_types";
import {
  DOMAIN_AUTOMATION_SCRIPT,
  automationScriptSignPayload,
  computeAutomationScriptSha256,
} from "@misty/work/devices/signed_records";
import type { StoredBotRecord } from "@/features/sessions";
import { signDeviceRecordWithBiometrics } from "@/native/agent_control";
import {
  cronFromScheduleValue,
  localTimezoneName,
  previewRunsForSchedule,
  scheduleValueFromCron,
} from "./automation_schedule_adapter";
import { automationNote, type useBotAutomations } from "./bot_automations";
import { SelfSavingText } from "./SelfSavingText";

const runTones: Partial<Record<BotAutomationRunRecord["state"], "green" | "red" | "blue">> = {
  completed: "green",
  quiet: "green",
  woke_bot: "green",
  failed: "red",
  running: "blue",
};

/** One automation, open beside the list. Every change is saved as it is made. */
export function AutomationDetails({
  automation,
  bot,
  automations,
  onOpenBot,
}: {
  automation: BotAutomationRecord;
  bot: StoredBotRecord;
  automations: ReturnType<typeof useBotAutomations>;
  onOpenBot(): void;
}) {
  const { api, act, put, save, remove } = automations;
  const [when, setWhen] = useState<AutomationScheduleValue | null>(null);
  const [runs, setRuns] = useState<BotAutomationRunRecord[]>([]);
  const timezone = automation.timezone || localTimezoneName();
  const schedule = when ?? scheduleValueFromCron(automation.cron_expr);
  const preview = useMemo(() => previewRunsForSchedule(schedule, timezone), [schedule, timezone]);
  const scriptPending = needsScriptApproval(automation);
  const script = automation.pending_script_text || automation.script_text;
  const note = automationNote(automation);

  // Read again when it has run, which moves the time it last ran at.
  useEffect(() => {
    let live = true;
    void api
      .history(automation.id, 10)
      .then((rows) => live && setRuns(rows))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [api, automation.id, automation.last_run_at]);

  const change = (next: Partial<Pick<BotAutomationRecord, "name" | "cron_expr" | "prompt">>) =>
    void save({
      id: automation.id,
      bot_id: automation.bot_id,
      device_id: automation.device_id,
      name: automation.name,
      cron_expr: automation.cron_expr,
      timezone,
      enabled: automation.enabled,
      prompt: automation.prompt,
      expected_revision: automation.revision,
      ...next,
    });

  const approveScript = () =>
    act(async () => {
      const sha =
        automation.pending_script_sha256 ||
        automation.script_sha256 ||
        (await computeAutomationScriptSha256(script, automation.script_tools ?? []));
      const signed = await signDeviceRecordWithBiometrics({
        accountId: bot.account || "local",
        domain: DOMAIN_AUTOMATION_SCRIPT,
        payloadJson: automationScriptSignPayload(sha),
        version: automation.revision + 1,
        reason: `Let ${bot.name} run this script`,
        requireBiometric: true,
      });
      put(
        await api.approveScript(automation.id, {
          device_id: signed.signerDeviceId,
          script_approval_sig: signed.signature,
        }),
      );
    });

  const runNow = () =>
    act(async () => {
      const run = await api.runNow(automation.id);
      setRuns((current) => [run, ...current]);
      notify({ message: `Started “${automation.name}”` });
    });

  return (
    <div
      data-testid={`automation-${automation.id}`}
      className="misty-scrollbar-rounded flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-3"
    >
      {note ? (
        <Text size="meta" tone="waiting" wrap>
          {note}
        </Text>
      ) : null}
      {scriptPending ? (
        <div className="flex flex-col gap-2">
          {automation.pending_script_text && automation.script_text ? (
            <DiffView
              input={{
                path: "script.sh",
                before: automation.script_text,
                after: automation.pending_script_text,
              }}
            />
          ) : (
            <CodeBlock code={script} language="bash" />
          )}
          <div>
            <Button size="sm" variant="primary" onClick={() => void approveScript()}>
              Allow
            </Button>
          </div>
        </div>
      ) : null}
      <Field label="Name">
        <SelfSavingText label="Name" value={automation.name} onSave={(name) => change({ name })} />
      </Field>
      {automation.prompt || !script ? (
        <Field label="What it does">
          <SelfSavingText
            label="What it does"
            lines={4}
            value={automation.prompt}
            onSave={(prompt) => change({ prompt })}
          />
        </Field>
      ) : null}
      <AutomationTimeEditor
        value={schedule}
        onChange={(next) => {
          setWhen(next);
          const { cron } = cronFromScheduleValue(next);
          if (cron && cron !== automation.cron_expr) change({ cron_expr: cron });
        }}
        timezone={timezone}
        nextRuns={preview.nextRuns}
        error={preview.error}
      />
      <RowGroupSection title="Done by">
        <ListRow
          leading={
            <BotIcon
              state="idle"
              seed={bot.botId}
              variant={bot.avatar || undefined}
              className="size-5"
            />
          }
          label={bot.name}
          onOpen={onOpenBot}
        />
      </RowGroupSection>
      {runs.length ? (
        <RowGroupSection title="Earlier runs">
          {runs.map((run) => (
            <ListRow
              key={run.id}
              label={new Date(run.started_at).toLocaleString()}
              description={run.error_text || undefined}
              trailing={<Badge tone={runTones[run.state]}>{automationRunWords[run.state]}</Badge>}
            />
          ))}
        </RowGroupSection>
      ) : null}
      <div className="flex items-center justify-between gap-2">
        <Button size="sm" variant="quiet" onClick={() => void remove(automation)}>
          Remove
        </Button>
        <Button size="sm" disabled={scriptPending} onClick={() => void runNow()}>
          Run now
        </Button>
      </div>
    </div>
  );
}
