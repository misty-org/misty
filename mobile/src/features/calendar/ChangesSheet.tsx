import type {
  CalendarChangeRecord,
  CalendarEventRecord,
} from "@misty/core/calendar/calendarTypes";
import {
  BottomSheet,
  Button,
  ButtonPair,
  GroupRow,
  Notice,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import { RotateCcw } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBots } from "@/state/botStore";
import { useCalendar } from "@/state/calendarStore";
import { useCalendarTimezone } from "./dayPlan";
import { momentWords, whenWords } from "./words";

/** What a change does to each item, one line each. */
function linesOf(change: CalendarChangeRecord, timezone: string): string[] {
  const before = new Map(change.before.map((item) => [item.id, item]));
  const line = (after: CalendarEventRecord) => {
    const was = before.get(after.id);
    before.delete(after.id);
    if (!was) return `Adds ${after.title}. ${whenWords(after, timezone)}`;
    if (after.trashed_at && !was.trashed_at) return `Trashes ${after.title}`;
    if (was.trashed_at && !after.trashed_at) return `Brings back ${after.title}`;
    const [from, to] = [whenWords(was, timezone), whenWords(after, timezone)];
    return from === to ? `Changes ${after.title}` : `Moves ${after.title} from ${from} to ${to}`;
  };
  return [...change.after.map(line), ...[...before.values()].map((was) => `Trashes ${was.title}`)];
}

/** What Bots suggest for the calendar, and what they already changed on it. */
export function ChangesSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const timezone = useCalendarTimezone();
  const { suggestions, recentChanges, acceptSuggestion, declineSuggestion, undoChange } =
    useCalendar();
  const bots = useBots((state) => state.bots);
  const [left, setLeft] = useState<string>();
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setProblem(undefined);
      setLeft(undefined);
    }
  }
  const byWhom = (change: CalendarChangeRecord) =>
    change.actor_kind === "bot"
      ? (bots.find((bot) => bot.id === change.actor_bot_id)?.name ?? "A Bot")
      : change.actor_kind === "server"
        ? "Misty"
        : "You";
  return (
    <BottomSheet open={open} onClose={onClose} title="Bot changes">
      <View className="gap-3 pb-2">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        {left ? <Notice message={left} className="mx-3" /> : null}
        <SectionHeading title="Bot suggestions" count={suggestions.length} />
        {suggestions.length ? (
          suggestions.map((change) => (
            <View
              key={change.id}
              className="mx-3 gap-2.5 rounded-xl border-[0.5px] border-charcoal-border-strong bg-composer p-3"
            >
              <View className="gap-1">
                <Text tone="bright" weight="medium">
                  {change.note || "Proposed schedule update"}
                </Text>
                <Text
                  size="caption"
                  tone="muted"
                >{`${byWhom(change)}, ${momentWords(change.created_at)}`}</Text>
              </View>
              {linesOf(change, timezone).map((line, at) => (
                <Text key={at} size="meta" tone="muted">
                  {line}
                </Text>
              ))}
              <ButtonPair>
                <Button
                  size="md"
                  variant="quiet"
                  label="Decline"
                  busy={doing === `no:${change.id}`}
                  disabled={Boolean(doing)}
                  onPress={() => void run(`no:${change.id}`, () => declineSuggestion(change.id))}
                />
                <Button
                  size="md"
                  variant="primary"
                  label="Accept"
                  busy={doing === `yes:${change.id}`}
                  disabled={Boolean(doing)}
                  onPress={() => void run(`yes:${change.id}`, () => acceptSuggestion(change.id))}
                />
              </ButtonPair>
            </View>
          ))
        ) : (
          <Text tone="muted" className="px-4">
            No pending suggestions
          </Text>
        )}
        <SectionHeading title="Bot change history" count={recentChanges.length} />
        {recentChanges.length ? (
          <RowGroup note="Undo any recent change applied to your calendar.">
            {recentChanges.map((change) => (
              <GroupRow
                key={change.id}
                label={change.note || "Calendar update"}
                line={`${byWhom(change)}, ${momentWords(change.created_at)}`}
                end={
                  <Button
                    size="sm"
                    variant="secondary"
                    icon={RotateCcw}
                    label="Undo"
                    busy={doing === change.id}
                    disabled={Boolean(doing)}
                    onPress={() =>
                      void run(change.id, async () => setLeft(await undoChange(change.id)))
                    }
                  />
                }
              />
            ))}
          </RowGroup>
        ) : (
          <Text tone="muted" className="px-4">
            No recent Bot changes
          </Text>
        )}
      </View>
    </BottomSheet>
  );
}
