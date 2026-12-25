import { isWaitingLate, needsScriptApproval, pausedByFailures } from "@misty/work/bots/automation_state";
import type { BotAutomationRecord, BotAutomationRunRecord } from "@misty/work/bots/bot_automation_types";
import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { whenText } from "@misty/work/bots/schedule_times";
import { ActionSheet, afterSheet, Badge, Button, ConfirmSheet, EmptyState, GroupRow, IconButton, Notice, PageHeader, RowGroup, SectionHeading, Spinner, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Ellipsis, Monitor, Pause, Pencil, Play, ShieldCheck, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/model/asked";
import { botAutomationsApi, useBots, useBotSync } from "@/model/bot_store";
import { useLoaded } from "@/model/loaded";
import type { Pages } from "@/shell/pages";
import { DeviceSheet } from "@/work/composer/DeviceSheet";
import { useDeviceName } from "./names";
import { Quiet } from "./parts";
import { ScheduleSheet } from "./ScheduleSheet";
import { ScriptChange } from "./ScriptChange";

const runTone = { completed: "green", quiet: "green", failed: "red", running: "blue", woke_bot: "blue", skipped: undefined } as const satisfies Record<BotAutomationRunRecord["state"], string | undefined>;

/** One automation of a Bot: what it does, how it stands, and how it went lately. */
export function AutomationScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotAutomation">) {
  const { botId, id } = route.params;
  useBotSync(botId);
  const bot = useBots((state) => state.bots.find((item) => item.id === botId));
  const automation = useBots((state) => state.automations.find((item) => item.id === id));
  return (
    <View className="flex-1 bg-charcoal-bg">
      {bot && automation ? (
        <Opened bot={bot} automation={automation} onBack={navigation.goBack} />
      ) : (
        <>
          <PageHeader title="Automation" onBack={navigation.goBack} />
          <EmptyState title="This automation was deleted" />
        </>
      )}
    </View>
  );
}

function Opened({ bot, automation, onBack }: { bot: SignedBotRecord; automation: BotAutomationRecord; onBack: () => void }) {
  const { bottom } = useSafeAreaInsets();
  const nameOf = useDeviceName();
  const [sheet, setSheet] = useState<"menu" | "edit" | "delete" | "move" | "run">();
  const close = () => setSheet(undefined);
  const { doing, problem, setProblem, run } = useDoing();
  const { answer: runs, problem: noRuns, reload } = useLoaded(`${automation.id} ${automation.updated_at} ${automation.last_run_at}`, () => botAutomationsApi.history(automation.id, 20));
  const pending = needsScriptApproval(automation);
  const failed = pausedByFailures(automation);
  const late = isWaitingLate(automation);
  const computer = nameOf(automation.device_id);
  // Only what changed is shown when the rest was approved before. Otherwise all of it has to be read.
  const approved = automation.script_sha256 && automation.script_sha256 === automation.script_approved_sha256 ? automation.script_text : "";

  const setEnabled = (enabled: boolean) => void run("enabled", () => useBots.getState().setAutomationEnabled(automation.id, enabled));
  const moveTo = (deviceId: string) =>
    useBots.getState().saveAutomation({
      id: automation.id,
      bot_id: automation.bot_id,
      device_id: deviceId,
      name: automation.name,
      cron_expr: automation.cron_expr,
      expected_revision: automation.revision,
    });
  const runNow = (deviceId?: string) =>
    void run("run", async () => {
      const at = deviceId && deviceId !== automation.device_id ? await moveTo(deviceId) : automation;
      await useBots.getState().runAutomationNow(at);
      reload();
    });

  return (
    <>
      <PageHeader title={automation.name} line={bot.name} onBack={onBack} actions={<IconButton label="More" icon={Ellipsis} onPress={() => setSheet("menu")} />} />
      <ScrollView className="flex-1" contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-2" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
        {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-3" /> : null}
        <View className="flex-row flex-wrap items-center gap-2 px-4">
          <Badge label={automation.enabled ? "Active" : "Paused"} tone={automation.enabled ? "green" : undefined} />
          {automation.quiet_streak > 0 ? <Badge label={`Quiet ${automation.quiet_streak}`} /> : null}
          {automation.creator_kind === "bot" ? <Badge label={`Made by ${bot.name}`} /> : null}
        </View>
        {failed ? <Notice tone="error" message={`Paused after 5 consecutive failures.${automation.last_result ? ` ${automation.last_result}` : ""}`} action={{ label: "Turn back on", onPress: () => setEnabled(true) }} className="mx-3" /> : null}
        {late && automation.late_after ? (
          <View className="mx-3 gap-2.5 rounded-xl bg-row-hover p-3.5">
            <Text size="meta" tone="waiting">{`Waiting for ${computer} since ${new Date(automation.late_after).toLocaleString()}`}</Text>
            <View className="flex-row flex-wrap gap-2">
              <Button label="Change device" disabled={Boolean(doing)} onPress={() => setSheet("move")} />
              <Button label="Run now on another device" disabled={Boolean(doing)} onPress={() => setSheet("run")} />
            </View>
          </View>
        ) : null}

        <RowGroup>
          <GroupRow label="When" value={whenText(automation.cron_expr)} />
          <GroupRow label="Time zone" value={automation.timezone} />
          <GroupRow label="Computer" value={computer} acts disabled={Boolean(doing)} onPress={() => setSheet("move")} />
          {automation.next_run_at && automation.enabled ? <GroupRow label="Next run" value={new Date(automation.next_run_at).toLocaleString()} /> : null}
        </RowGroup>

        {automation.prompt ? (
          <View className="gap-1">
            <SectionHeading title="Prompt" />
            <Text className="px-4">{automation.prompt}</Text>
          </View>
        ) : null}

        {automation.script_text || automation.pending_script_text ? (
          <View className="gap-2">
            <SectionHeading title="Script" />
            {pending ? <Text size="meta" tone="waiting" className="px-4">You have to approve this script before it runs, in Bypass mode too.</Text> : null}
            <ScriptChange before={automation.pending_script_text ? approved : ""} after={automation.pending_script_text || automation.script_text} />
            {pending ? <Button variant="primary" icon={ShieldCheck} label="Approve script" busy={doing === "approve"} disabled={Boolean(doing)} className="mx-3 self-end" onPress={() => void run("approve", () => useBots.getState().approveAutomationScript(automation))} /> : null}
          </View>
        ) : null}

        <Button size="lg" icon={Play} label="Run now" busy={doing === "run"} disabled={Boolean(doing) || pending} className="mx-3" onPress={() => runNow()} />

        <View className="gap-1">
          <SectionHeading title="Recent runs" />
          {noRuns ? (
            <Notice tone="error" message={noRuns} action={{ label: "Try again", onPress: reload }} className="mx-3" />
          ) : !runs ? (
            <View className="items-center py-4"><Spinner label="Opening the runs" /></View>
          ) : runs.length ? (
            <RowGroup>
              {runs.map((item) => {
                const label = item.state.replace(/_/g, " ");
                return (
                  <GroupRow
                    key={item.id}
                    label={new Date(item.started_at).toLocaleString()}
                    line={[nameOf(item.device_id), item.missed_count > 0 ? `${item.missed_count} missed before it` : undefined, item.error_text || item.stdout_excerpt].filter(Boolean).join("\n")}
                    lines={4}
                    end={<Badge label={label} tone={runTone[item.state]} />}
                    spoken={label}
                  />
                );
              })}
            </RowGroup>
          ) : (
            <Quiet>No runs recorded yet.</Quiet>
          )}
        </View>
      </ScrollView>

      <ActionSheet
        open={sheet === "menu"}
        onClose={close}
        label={automation.name}
        rows={[
          { label: "Edit", icon: Pencil, onPress: () => afterSheet(() => setSheet("edit")) },
          { label: "Change device", icon: Monitor, onPress: () => afterSheet(() => setSheet("move")) },
          { label: automation.enabled ? "Pause" : "Turn on", icon: automation.enabled ? Pause : Play, onPress: () => setEnabled(!automation.enabled) },
          { label: "Delete", icon: Trash2, danger: true, onPress: () => afterSheet(() => setSheet("delete")) },
        ]}
      />
      <ScheduleSheet bot={bot} automation={automation} open={sheet === "edit"} onClose={close} />
      <DeviceSheet open={sheet === "move"} onClose={close} title="Change device" note="From now on this automation runs there." selectedDeviceId={automation.device_id} requirements={{ provider: bot.provider }} onSelect={(deviceId) => void run("move", () => moveTo(deviceId))} />
      <DeviceSheet open={sheet === "run"} onClose={close} title="Run now on" note="This automation moves there and runs right away." selectedDeviceId={automation.device_id} requirements={{ provider: bot.provider }} onSelect={runNow} />
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={close}
        title={`Delete “${automation.name}”?`}
        body="It stops running. You can restore it for 30 days."
        confirm="Delete"
        danger
        onConfirm={async () => {
          await useBots.getState().trashAutomation(automation.id);
          onBack();
        }}
      />
    </>
  );
}
