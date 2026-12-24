import { useCallback, useEffect, useMemo, useState } from "react";
import { Plus, RefreshCw } from "lucide-react";
import {
  ActivitySection,
  AutomationTimeEditor,
  Button,
  ChoiceGroup,
  Field,
  FieldError,
  IconButton,
  Input,
  OptionSelect,
  RowTools,
  Surface,
  Text,
  Textarea,
  notify,
  type AutomationScheduleValue,
} from "@misty/ui";
import { createBotAutomationsApi } from "@misty/work/bots/bot_automations_api";
import type {
  BotAutomationRecord,
  BotAutomationRunRecord,
} from "@misty/work/bots/bot_automation_types";
import type { ReachableDeviceOption } from "@misty/work/devices/device_picker";
import type { TrustedDeviceRecord } from "@misty/work/devices/device_trust_types";
import {
  DOMAIN_AUTOMATION_SCRIPT,
  automationScriptSignPayload,
  computeAutomationScriptSha256,
} from "@misty/work/devices/signed_records";
import { apiRequest } from "@/api/client/request";
import type { StoredBotRecord } from "@/features/sessions";
import { signDeviceRecordWithBiometrics } from "@/native/agent_control";
import { errorText } from "@/shared/lib/format";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import {
  cronFromScheduleValue,
  defaultAutomationSchedule,
  localTimezoneName,
  previewRunsForSchedule,
} from "./automation_schedule_adapter";
import { BotAutomationCard } from "./BotAutomationCard";

type AutomationKind = "prompt" | "script_prompt" | "script";

const KIND_OPTIONS = [
  { value: "prompt" as const, label: "Prompt only" },
  { value: "script_prompt" as const, label: "Script + prompt" },
  { value: "script" as const, label: "Script only" },
];

export function BotAutomationsPanel({
  bot,
  trustedDevices,
  reachableOptions,
}: {
  bot: StoredBotRecord;
  trustedDevices: readonly TrustedDeviceRecord[];
  reachableOptions: readonly ReachableDeviceOption[];
}) {
  const currentDeviceId = useCurrentDeviceId();
  const timezone = useMemo(() => localTimezoneName(), []);
  const [automations, setAutomations] = useState<BotAutomationRecord[]>([]);
  const [runsById, setRunsById] = useState<Record<string, BotAutomationRunRecord[]>>({});
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [kind, setKind] = useState<AutomationKind>("prompt");
  const [deviceId, setDeviceId] = useState(
    bot.default_device_id ?? trustedDevices[0]?.device_id ?? "",
  );
  const [promptText, setPromptText] = useState("");
  const [scriptText, setScriptText] = useState("");
  const [schedule, setSchedule] = useState<AutomationScheduleValue>(defaultAutomationSchedule);
  const [formError, setFormError] = useState<string | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);

  const api = useMemo(() => createBotAutomationsApi(apiRequest), []);

  const deviceNameOf = useCallback(
    (id: string) => trustedDevices.find((d) => d.device_id === id)?.name || id,
    [trustedDevices],
  );

  const loadAutomations = useCallback(async () => {
    try {
      const list = await api.list({ botId: bot.botId });
      setAutomations(list.filter((item) => !item.deleted_at));
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }, [api, bot.botId]);

  useEffect(() => {
    void loadAutomations();
  }, [loadAutomations]);

  const preview = useMemo(() => previewRunsForSchedule(schedule, timezone), [schedule, timezone]);
  const eligibleDevices = useMemo(
    () => reachableOptions.filter((opt) => opt.eligible),
    [reachableOptions],
  );
  const computerOptions = useMemo(
    () =>
      trustedDevices
        .filter((d) => d.platform === "macos" || d.platform === "windows" || d.platform === "linux")
        .map((d) => ({ value: d.device_id, label: d.name || d.device_id })),
    [trustedDevices],
  );

  async function handleSave() {
    if (!name.trim()) {
      setFormError("Enter a name for this automation.");
      return;
    }
    if (!deviceId) {
      setFormError("Bind this automation to one named computer.");
      return;
    }
    const cronRes = cronFromScheduleValue(schedule);
    if (!cronRes.cron) {
      setFormError(cronRes.error || "Invalid schedule.");
      return;
    }
    if (kind !== "script" && !promptText.trim()) {
      setFormError("Enter a prompt for this automation.");
      return;
    }
    if (kind !== "prompt" && !scriptText.trim()) {
      setFormError("Enter a script for this automation.");
      return;
    }
    setBusyKey("save");
    setFormError(null);
    try {
      const saved = await api.save({
        bot_id: bot.botId,
        device_id: deviceId,
        name: name.trim(),
        cron_expr: cronRes.cron,
        timezone,
        enabled: true,
        prompt: kind === "script" ? "" : promptText.trim(),
        script_text: kind === "prompt" ? "" : scriptText,
      });
      setAutomations((prev) => [saved, ...prev.filter((item) => item.id !== saved.id)]);
      setAdding(false);
      setName("");
      setPromptText("");
      setScriptText("");
    } catch (err) {
      setFormError(errorText(err));
    } finally {
      setBusyKey(null);
    }
  }

  async function handleApproveScript(automation: BotAutomationRecord) {
    setBusyKey(`approve:${automation.id}`);
    try {
      const scriptToSign = automation.pending_script_text || automation.script_text;
      const sha =
        automation.pending_script_sha256 ||
        automation.script_sha256 ||
        (await computeAutomationScriptSha256(scriptToSign, automation.script_tools ?? []));
      const signed = await signDeviceRecordWithBiometrics({
        accountId: bot.account || "local",
        domain: DOMAIN_AUTOMATION_SCRIPT,
        payloadJson: automationScriptSignPayload(sha),
        version: automation.revision + 1,
        reason: `Approve automation script for ${automation.name}`,
        requireBiometric: true,
      });
      const updated = await api.approveScript(automation.id, {
        device_id: currentDeviceId || signed.signer_device_id,
        script_approval_sig: signed.signature,
      });
      setAutomations((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      notify({ message: `Approved script for ${automation.name}.` });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleChangeDevice(automation: BotAutomationRecord, nextDeviceId: string) {
    setBusyKey(`device:${automation.id}`);
    try {
      const updated = await api.save({
        id: automation.id,
        bot_id: automation.bot_id,
        device_id: nextDeviceId,
        name: automation.name,
        cron_expr: automation.cron_expr,
        timezone: automation.timezone,
        enabled: automation.enabled,
        prompt: automation.prompt,
        expected_revision: automation.revision,
      });
      setAutomations((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
      notify({ message: `Moved "${automation.name}" to ${deviceNameOf(nextDeviceId)}.` });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleRunNow(automation: BotAutomationRecord, overrideDeviceId?: string) {
    setBusyKey(`run:${automation.id}`);
    try {
      if (overrideDeviceId && overrideDeviceId !== automation.device_id) {
        await handleChangeDevice(automation, overrideDeviceId);
      }
      const run = await api.runNow(automation.id);
      setRunsById((prev) => ({
        ...prev,
        [automation.id]: [run, ...(prev[automation.id] ?? [])],
      }));
      notify({ message: `Started "${automation.name}".` });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleToggleEnabled(automation: BotAutomationRecord, enabled: boolean) {
    try {
      const updated = await api.setEnabled(automation.id, enabled);
      setAutomations((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }

  async function handleDelete(automation: BotAutomationRecord) {
    try {
      await api.trash(automation.id);
      setAutomations((prev) => prev.filter((item) => item.id !== automation.id));
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }

  async function loadHistory(automationId: string) {
    try {
      const rows = await api.history(automationId, 10);
      setRunsById((prev) => ({ ...prev, [automationId]: rows }));
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    }
  }

  return (
    <ActivitySection
      title="Automations"
      subject={automations.length > 0 ? String(automations.length) : undefined}
      end={
        <RowTools>
          <IconButton label="Refresh automations" onClick={() => void loadAutomations()}>
            <RefreshCw />
          </IconButton>
          <IconButton label="Add automation" onClick={() => setAdding((v) => !v)}>
            <Plus />
          </IconButton>
        </RowTools>
      }
    >
      <div className="flex flex-col gap-3" data-testid="bot-automations-panel">
        {adding ? (
          <Surface tone="card" edge="hairline" radius="xl" className="flex flex-col gap-3 p-3">
            <Field label="Name">
              <Input
                placeholder="Morning triage"
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            </Field>
            <Field label="Computer">
              <OptionSelect
                aria-label="Automation computer"
                value={deviceId}
                options={computerOptions}
                onValueChange={setDeviceId}
              />
            </Field>
            <Field label="Type">
              <ChoiceGroup<AutomationKind>
                label="Automation type"
                value={kind}
                options={KIND_OPTIONS}
                onChange={setKind}
              />
            </Field>
            <AutomationTimeEditor
              value={schedule}
              onChange={setSchedule}
              timezone={timezone}
              nextRuns={preview.nextRuns}
              error={preview.error}
            />
            {kind !== "prompt" ? (
              <Field label="Script (requires owner signature before running)">
                <Textarea
                  rows={4}
                  placeholder="#!/usr/bin/env bash"
                  value={scriptText}
                  onChange={(e) => setScriptText(e.target.value)}
                />
              </Field>
            ) : null}
            {kind !== "script" ? (
              <Field label="Prompt">
                <Textarea
                  rows={3}
                  placeholder="What should this Bot check or prepare?"
                  value={promptText}
                  onChange={(e) => setPromptText(e.target.value)}
                />
              </Field>
            ) : null}
            {formError ? <FieldError message={formError} /> : null}
            <div className="flex items-center justify-between gap-2">
              <Button size="sm" variant="secondary" onClick={() => setAdding(false)}>
                Cancel
              </Button>
              <Button
                size="sm"
                variant="primary"
                disabled={busyKey === "save"}
                onClick={() => void handleSave()}
              >
                Save automation
              </Button>
            </div>
          </Surface>
        ) : null}

        {automations.length === 0 ? (
          <Text size="meta" tone="muted">
            No automations yet.
          </Text>
        ) : (
          automations.map((auto) => (
            <BotAutomationCard
              key={auto.id}
              automation={auto}
              deviceName={deviceNameOf(auto.device_id)}
              computerOptions={computerOptions}
              eligibleDevices={eligibleDevices}
              runs={runsById[auto.id] ?? []}
              busyKey={busyKey}
              onToggleEnabled={(enabled) => void handleToggleEnabled(auto, enabled)}
              onApproveScript={() => void handleApproveScript(auto)}
              onChangeDevice={(nextDev) => void handleChangeDevice(auto, nextDev)}
              onRunNow={(overrideDev) => void handleRunNow(auto, overrideDev)}
              onDelete={() => void handleDelete(auto)}
              onLoadHistory={() => void loadHistory(auto.id)}
            />
          ))
        )}
      </div>
    </ActivitySection>
  );
}
