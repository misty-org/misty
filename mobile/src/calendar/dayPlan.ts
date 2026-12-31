import {
  buildWeekGrid,
  computeCalendarShortfalls,
  wallTimeOf,
} from "@misty/work/calendar/weekLayout";
import type { SpaceTask } from "@misty/work/tasks/taskTypes";
import type { PhoneDayPlan } from "@misty-ui/mobile";
import { useMemo } from "react";
import { useBots } from "@/model/botStore";
import { useCalendar, type DayKey } from "@/model/calendarStore";
import { useChats } from "@/model/chatStore";

type Plan = Parameters<typeof PhoneDayPlan>[0];
type DueItem = Plan["dueItems"][number];
type MutedEvent = NonNullable<Plan["events"]>[number];
type Session = Plan["sessions"][number];

const taskPrefix = "space-task:";

export const phoneTimezone = () => Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
export const useCalendarTimezone = () =>
  useCalendar((state) => state.settings.timezone) || phoneTimezone();

/** The week as the day plan draws it with the tasks that are due, and what each thing on it is. */
export function useDayPlan(tasks: readonly SpaceTask[]) {
  const { weekStart, settings, events, shortfalls, pagesById } = useCalendar();
  const bots = useBots((state) => state.bots);
  const spaces = useChats((state) => state.spaces);
  const timezone = useCalendarTimezone();

  return useMemo(() => {
    const clock = (iso: string | null) => (iso ? wallTimeOf(iso, timezone).clock : undefined);
    const wontFit = shortfalls.length
      ? shortfalls
      : computeCalendarShortfalls(events, settings, new Date().toISOString());
    const shortById = new Map(wontFit.map((item) => [item.due_item_id, item]));
    const dueItems: DueItem[] = [];
    const muted: MutedEvent[] = [];
    const sessions: Session[] = [];
    // One event that repeats is on the plan several times.
    const eventIds: Record<string, string> = {};

    for (const column of buildWeekGrid(events, weekStart, timezone).days) {
      const day = column.dayKey as DayKey;
      for (const item of column.dueItems) {
        const short = shortById.get(item.id);
        shortById.delete(item.id);
        eventIds[item.id] = item.id;
        dueItems.push({
          id: item.id,
          title: item.title,
          dueDay: day,
          dueTimeLabel: item.all_day ? undefined : clock(item.due_at),
          source: item.source_site || undefined,
          href: item.link || undefined,
          linkLabel: item.source_site || undefined,
          shortfall: Boolean(short),
          shortfallMinutes: short?.missing_minutes,
          shortfallReason: short?.reason || item.unscheduled_reason || undefined,
          completed: item.done_at !== null,
        });
      }
      for (const { event, occurrenceKey } of column.allDay) {
        eventIds[occurrenceKey] = event.id;
        muted.push({
          id: occurrenceKey,
          title: event.title,
          day,
          startMinute: 0,
          endMinute: 24 * 60,
          calendarName: event.source_site || undefined,
        });
      }
      for (const block of column.blocks) {
        const { event, occurrenceKey } = block.occurrence;
        eventIds[occurrenceKey] = event.id;
        const place = {
          id: occurrenceKey,
          title: event.title,
          day,
          startMinute: Math.round(block.startMinutes),
          endMinute: Math.round(block.endMinutes),
        };
        if (event.kind !== "work_session") {
          muted.push({ ...place, calendarName: event.source_site || undefined });
          continue;
        }
        const byBot = event.created_by_kind === "bot";
        const bot = byBot ? bots.find((item) => item.id === event.created_by_bot_id) : undefined;
        sessions.push({
          ...place,
          actor: event.created_by_kind,
          botName: byBot ? (bot?.name ?? "Bot") : undefined,
          botSeed: event.created_by_bot_id || event.id,
          botVariant: bot?.avatar || undefined,
          completed: event.done_at !== null,
          movedNote: event.moved_note || undefined,
          attachedPage: event.attached_page_id
            ? {
                id: event.attached_page_id,
                title: pagesById[event.attached_page_id]?.title || "Attached page",
              }
            : undefined,
          dueItemId: event.linked_due_id || undefined,
        });
      }
    }

    // What won't fit is never hidden, even when it is due in another week.
    for (const short of shortById.values()) {
      eventIds[short.due_item_id] = short.due_item_id;
      const due = wallTimeOf(short.due_at, timezone);
      dueItems.push({
        id: short.due_item_id,
        title: short.title,
        dueDay: due.day as DayKey,
        dueTimeLabel: due.clock,
        shortfall: true,
        shortfallMinutes: short.missing_minutes,
        shortfallReason: short.reason,
        completed: false,
      });
    }

    for (const task of tasks) {
      if (!task.due_on) continue;
      dueItems.push({
        id: `${taskPrefix}${task.id}`,
        title: task.title,
        dueDay: task.due_on as DayKey,
        source: spaces.find((item) => item.id === task.space_id)?.name,
        linkLabel: task.key,
        completed: false,
      });
    }

    return {
      dueItems,
      events: muted,
      sessions,
      eventIdOf: (planId: string) => eventIds[planId] ?? planId,
      /** Set for a task, which opens as one and isn't changed here. */
      taskOf: (planId: string) =>
        planId.startsWith(taskPrefix)
          ? tasks.find((task) => task.id === planId.slice(taskPrefix.length))
          : undefined,
    };
  }, [bots, events, pagesById, settings, shortfalls, spaces, tasks, timezone, weekStart]);
}
