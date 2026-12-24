import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { cronFromFriendly, friendlyFromCron, nextScheduleRuns, validateCron } from "@misty/work/bots/schedule_times";
import { BottomSheet, Button, ButtonPair, ChoiceGroup, Field, Notice, SectionHeading, Text } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";
import { ComputerChoices } from "./ComputerChoices";
import { SchedulePicker } from "./SchedulePicker";

type Kind = "prompt" | "script_prompt" | "script";
const kinds: { value: Kind; label: string }[] = [
  { value: "prompt", label: "Prompt" },
  { value: "script_prompt", label: "Script and prompt" },
  { value: "script", label: "Script" },
];

const formOf = (bot: SignedBotRecord, automation?: BotAutomationRecord) => ({
  name: automation?.name ?? "",
  kind: (automation?.script_text ? (automation.prompt ? "script_prompt" : "script") : "prompt") as Kind,
  prompt: automation?.prompt ?? "",
  script: automation?.script_text ?? "",
  schedule: friendlyFromCron(automation?.cron_expr ?? "0 9 * * 1-5"),
  deviceId: automation?.device_id ?? bot.default_device_id ?? "",
  timezone: automation?.timezone || Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
});

function nextRuns(cron: string, timezone: string) {
  try {
    const shown = new Intl.DateTimeFormat(undefined, { timeZone: timezone, weekday: "short", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
    return nextScheduleRuns(cron, { count: 3, timezone }).map((date) => shown.format(date));
  } catch {
    return [];
  }
}

/** A new automation of a Bot, or one to change. It belongs to one named computer and waits for it. */
export function ScheduleSheet({ bot, automation, open, onClose }: { bot: SignedBotRecord; automation?: BotAutomationRecord; open: boolean; onClose: () => void }) {
  const [form, setForm] = useState(() => formOf(bot, automation));
  const [wasOpen, setWasOpen] = useState(open);
  const { doing, problem, setProblem, run } = useDoing();
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setForm(formOf(bot, automation));
      setProblem(undefined);
    }
  }
  const change = (edit: Partial<typeof form>) => setForm((now) => ({ ...now, ...edit }));
  const checked = validateCron(cronFromFriendly(form.schedule));
  const noDay = form.schedule.kind === "weekdays" && !form.schedule.days.length;
  const usesPrompt = form.kind !== "script";
  const usesScript = form.kind !== "prompt";
  const runs = checked.valid && !noDay ? nextRuns(checked.normalized, form.timezone) : [];
  const ready = form.name.trim() && form.deviceId && checked.valid && !noDay && (!usesPrompt || form.prompt.trim()) && (!usesScript || form.script.trim());

  const save = () =>
    run("save", async () => {
      if (!checked.valid) throw new Error(checked.error);
      const script = usesScript ? form.script : "";
      await useBots.getState().saveAutomation({
        id: automation?.id,
        bot_id: bot.id,
        device_id: form.deviceId,
        name: form.name.trim(),
        prompt: usesPrompt ? form.prompt.trim() : "",
        // A script that is sent again has to be approved again, so one that didn't change stays out.
        ...(script === (automation?.script_text ?? "") ? {} : { script_text: script }),
        cron_expr: checked.normalized,
        timezone: form.timezone,
        enabled: automation?.enabled ?? true,
        expected_revision: automation?.revision,
      });
      onClose();
    });

  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title={automation ? "Edit automation" : "New automation"}
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button size="lg" variant="quiet" label="Cancel" disabled={Boolean(doing)} onPress={onClose} />
          <Button size="lg" variant="primary" label="Save automation" busy={Boolean(doing)} disabled={!ready} onPress={() => void save()} />
        </ButtonPair>
      }
    >
      <View className="gap-4 pb-4">
        <View className="gap-3 px-3">
          {problem ? <Notice tone="error" message={problem} /> : null}
          <Field label="Name" placeholder="Morning triage" value={form.name} onChangeText={(name) => change({ name })} />
          <ChoiceGroup label="Automation type" value={form.kind} options={kinds} onChange={(kind) => change({ kind })} />
          {usesScript ? (
            <Field multiline label="Script" hint="It runs only after you approve exactly this script." placeholder="#!/usr/bin/env bash" value={form.script} autoCapitalize="none" autoCorrect={false} spellCheck={false} onChangeText={(script) => change({ script })} className="min-h-28" />
          ) : null}
          {usesPrompt ? <Field multiline label="Prompt" placeholder="What should this Bot check or prepare?" value={form.prompt} onChangeText={(prompt) => change({ prompt })} className="min-h-24" /> : null}
        </View>
        <View className="gap-1">
          <SectionHeading title="Computer" />
          <ComputerChoices provider={bot.provider} value={form.deviceId} onPick={(deviceId) => change({ deviceId })} />
        </View>
        <View className="gap-1">
          <SectionHeading title="When" />
          <SchedulePicker value={form.schedule} onChange={(schedule) => change({ schedule })} />
        </View>
        {runs.length ? (
          <View className="gap-1 px-4">
            <Text size="meta" weight="medium" tone="muted">{`Next runs, ${form.timezone}`}</Text>
            {runs.map((text) => <Text key={text} size="meta" tone="muted" className="tabular-nums">{text}</Text>)}
          </View>
        ) : null}
      </View>
    </BottomSheet>
  );
}
