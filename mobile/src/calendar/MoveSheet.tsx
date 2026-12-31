import type { CalendarEventRecord } from "@misty/work/calendar/calendarTypes";
import { computeUsableFreeSlots, wallTimeOf } from "@misty/work/calendar/weekLayout";
import { BottomSheet, GroupRow, Notice, RowGroup, Text } from "@misty-ui/mobile";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useCalendar } from "@/model/calendarStore";
import { useCalendarTimezone } from "./dayPlan";
import { dayWords, whenWords } from "./words";

const minute = 60_000;

/** Free times in the next week that a work session fits in. */
export function MoveSheet({
  open,
  event,
  onClose,
}: {
  open: boolean;
  event?: CalendarEventRecord;
  onClose: () => void;
}) {
  const timezone = useCalendarTimezone();
  const { events, settings, moveSession } = useCalendar();
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setProblem(undefined);
  }
  const slots = useMemo(() => {
    if (!open || !event) return [];
    const length =
      event.start_at && event.end_at
        ? Math.max(15, Math.round((Date.parse(event.end_at) - Date.parse(event.start_at)) / minute))
        : 60;
    // Its own time counts as free: it leaves it.
    const others = events.filter((item) => item.id !== event.id);
    return computeUsableFreeSlots(
      others,
      settings,
      new Date().toISOString(),
      new Date(Date.now() + 7 * 24 * 60 * minute).toISOString(),
      length,
    )
      .slice(0, 10)
      .map((slot) => ({
        start: slot.startAt,
        end: new Date(slot.startMs + length * minute).toISOString(),
      }));
  }, [event, events, open, settings]);
  if (!event) return null;
  return (
    <BottomSheet open={open} onClose={onClose} title={`Move “${event.title}”`}>
      <View className="gap-3 pb-2">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        {slots.length ? (
          <RowGroup note="These are free times in your usable hours.">
            {slots.map(({ start, end }) => {
              const from = wallTimeOf(start, timezone);
              return (
                <GroupRow
                  key={start}
                  label={dayWords(from.day)}
                  value={`${from.clock} – ${wallTimeOf(end, timezone).clock}`}
                  acts
                  busy={doing === start}
                  disabled={Boolean(doing)}
                  onPress={() =>
                    void run(start, async () => {
                      await moveSession(
                        event.id,
                        start,
                        end,
                        `Moved from ${whenWords(event, timezone)}`,
                      );
                      onClose();
                    })
                  }
                />
              );
            })}
          </RowGroup>
        ) : (
          <Text tone="muted" className="px-4 py-2">
            There is no free time in your usable hours in the next 7 days. You can still choose any
            time with Edit.
          </Text>
        )}
      </View>
    </BottomSheet>
  );
}
