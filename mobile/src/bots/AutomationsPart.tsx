import { isWaitingLate, needsScriptApproval, pausedByFailures } from "@misty/work/bots/automation_state";
import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { whenText } from "@misty/work/bots/schedule_times";
import { Badge, Button, GroupRow, Notice, RowGroup } from "@misty/ui-native";
import { CalendarClock, RotateCcw } from "lucide-react-native";
import { useState } from "react";
import { useDoing } from "@/model/asked";
import { botAutomationsApi, useBots } from "@/model/bot_store";
import { useLoaded } from "@/model/loaded";
import type { PagesNavigation } from "@/shell/pages";
import { useDeviceName } from "./names";
import { Quiet, Section } from "./parts";
import { ScheduleSheet } from "./ScheduleSheet";

/** How an automation stands, in a word. */
export function automationState(automation: BotAutomationRecord): { label: string; tone?: "green" | "amber" | "red" } {
  if (needsScriptApproval(automation)) return { label: "Approve script", tone: "amber" };
  if (pausedByFailures(automation)) return { label: "Failed", tone: "red" };
  if (isWaitingLate(automation)) return { label: "Waiting", tone: "amber" };
  return automation.enabled ? { label: "Active", tone: "green" } : { label: "Paused" };
}

/** What a Bot does on its own, and when. */
export function AutomationsPart({ bot, navigation, turn }: { bot: SignedBotRecord; navigation: PagesNavigation; turn: number }) {
  const all = useBots((state) => state.automations);
  const automations = all.filter((item) => item.bot_id === bot.id);
  const nameOf = useDeviceName();
  const [adding, setAdding] = useState(false);
  const { doing, problem, run } = useDoing();
  // Deleted ones can be brought back for 30 days.
  const { answer: every } = useLoaded(`${bot.id} ${automations.length} ${turn}`, () => botAutomationsApi.list({ botId: bot.id, includeDeleted: true }));
  const deleted = every?.filter((item) => item.deleted_at && !automations.some((kept) => kept.id === item.id)) ?? [];

  return (
    <>
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      <Section title="Schedules" count={automations.length} add={{ label: "Add a schedule", onPress: () => setAdding(true) }}>
        {automations.length ? (
          <RowGroup>
            {automations.map((item) => {
              const { label, tone } = automationState(item);
              return (
                <GroupRow
                  key={item.id}
                  icon={CalendarClock}
                  label={item.name}
                  line={`${whenText(item.cron_expr)} on ${nameOf(item.device_id)}`}
                  lines={2}
                  end={<Badge label={label} tone={tone} />}
                  spoken={label}
                  onPress={() => navigation.navigate("BotAutomation", { botId: bot.id, id: item.id })}
                />
              );
            })}
          </RowGroup>
        ) : (
          <Quiet>No schedules yet. Tell the Bot what to do and when, or add one here.</Quiet>
        )}
      </Section>
      {deleted.length ? (
        <Section title="Recently deleted" count={deleted.length}>
          <RowGroup note="Deleted schedules can be restored for 30 days.">
            {deleted.map((item) => (
              <GroupRow
                key={item.id}
                label={item.name}
                line={whenText(item.cron_expr)}
                end={<Button size="sm" icon={RotateCcw} label="Restore" busy={doing === item.id} disabled={Boolean(doing)} onPress={() => void run(item.id, () => useBots.getState().restoreAutomation(item.id))} />}
              />
            ))}
          </RowGroup>
        </Section>
      ) : null}
      <ScheduleSheet bot={bot} open={adding} onClose={() => setAdding(false)} />
    </>
  );
}
