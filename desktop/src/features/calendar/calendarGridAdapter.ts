import {
  dayString,
  formatClock,
  weekStartOf,
  type CalendarAllDayEvent,
  type CalendarDueItem,
  type CalendarMutedEvent,
  type CalendarWorkSession,
  type DayString,
  type UsableHoursRange,
  type UsableHoursWindow,
  type WeekStart,
} from "@misty-ui/desktop";
import type {
  CalendarEventRecord,
  CalendarSettingsRecord,
  CalendarShortfall,
  UsableHourWindow,
} from "@misty/work/calendar/calendarTypes";
import {
  buildWeekGrid,
  computeCalendarShortfalls,
  wallTimeOf,
} from "@misty/work/calendar/weekLayout";
import type { OwnerPageRecord } from "@misty/work/pages/pageTypes";
import { toneOfColor } from "./calendarKinds";
import type { CalendarTask } from "./calendarTasks";

export const DEFAULT_CALENDAR_SETTINGS: CalendarSettingsRecord = {
  timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
  usable_hours: [1, 2, 3, 4, 5].map((day) => ({ day, start: "09:00", end: "18:00" })),
  max_session_minutes: 90,
  reminder_minutes_before: 15,
  updated_at: "",
};

export function toDayString(date: Date): DayString {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}` as DayString;
}

export function startOfWeekDayString(
  anchor: Date = new Date(),
  weekStart: WeekStart = 1,
): DayString {
  return dayString(weekStartOf(anchor, weekStart));
}

export function shiftDayString(day: DayString, deltaDays: number): DayString {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!match) return startOfWeekDayString();
  const next = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]) + deltaDays);
  return toDayString(next);
}

/** The days a range of the calendar covers, as moments to ask the server for. */
export function weekRangeIso(weekStart: DayString, days = 7): { from: string; to: string } {
  const startMatch = /^(\d{4})-(\d{2})-(\d{2})$/.exec(weekStart);
  const year = Number(startMatch?.[1] ?? 2026);
  const month = Number(startMatch?.[2] ?? 1) - 1;
  const day = Number(startMatch?.[3] ?? 1);
  // Pad 1 day on each end so timezone offsets around midnight are always covered.
  const fromDate = new Date(Date.UTC(year, month, day - 1, 0, 0, 0));
  const toDate = new Date(Date.UTC(year, month, day + days + 1, 0, 0, 0));
  return { from: fromDate.toISOString(), to: toDate.toISOString() };
}

function parseHourNumber(clock: string, fallback: number): number {
  const match = /^(\d{1,2}):(\d{2})$/.exec(clock.trim());
  if (!match) return fallback;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  return Math.max(0, Math.min(24, hour + (minute >= 30 ? 1 : 0)));
}

export function toUsableHoursWindow(
  windows: readonly UsableHourWindow[] | undefined,
): UsableHoursWindow {
  if (!windows || windows.length === 0) {
    return { startHour: 9, endHour: 18 };
  }
  const byWeekday: Partial<Record<number, UsableHoursRange | null>> = {};
  for (let day = 0; day <= 6; day++) {
    const matches = windows.filter((entry) => entry.day === day);
    if (matches.length === 0) {
      byWeekday[day] = null;
      continue;
    }
    const startHour = Math.min(...matches.map((entry) => parseHourNumber(entry.start, 9)));
    const endHour = Math.max(...matches.map((entry) => parseHourNumber(entry.end, 18)));
    byWeekday[day] = { startHour, endHour: Math.max(startHour + 1, endHour) };
  }
  const active = Object.values(byWeekday).filter((range): range is UsableHoursRange =>
    Boolean(range),
  );
  const startHour = active.length > 0 ? Math.min(...active.map((r) => r.startHour)) : 9;
  const endHour = active.length > 0 ? Math.max(...active.map((r) => r.endHour)) : 18;
  return { startHour, endHour, byWeekday };
}

function formatDueClock(iso: string | null, timezone: string): string | undefined {
  if (!iso || !Number.isFinite(Date.parse(iso))) return undefined;
  try {
    const [hour = 0, minute = 0] = wallTimeOf(iso, timezone).clock.split(":").map(Number);
    return formatClock(hour * 60 + minute);
  } catch {
    return undefined;
  }
}

/** The color an item was given itself. */
const ownTone = (item: CalendarEventRecord) => (item.color ? toneOfColor(item.color) : undefined);

/** A task's id among the due items. */
export const taskDueId = (taskId: string) => `space-task:${taskId}`;

export interface CalendarGridViewData {
  dueItems: CalendarDueItem[];
  events: CalendarMutedEvent[];
  allDayEvents: CalendarAllDayEvent[];
  sessions: CalendarWorkSession[];
  usableHours: UsableHoursWindow;
  eventIdByGridId: Record<string, string>;
  taskByDueId: Record<string, CalendarTask>;
}

export function buildCalendarGridView(params: {
  weekStart: DayString;
  /** How many days from `weekStart` on. Defaults to a week. */
  days?: number;
  events: readonly CalendarEventRecord[];
  settings: CalendarSettingsRecord | null;
  shortfalls: readonly CalendarShortfall[];
  tasks: readonly CalendarTask[];
  pagesById: Readonly<Record<string, OwnerPageRecord>>;
  nowIso?: string;
}): CalendarGridViewData {
  const settings = params.settings ?? DEFAULT_CALENDAR_SETTINGS;
  const timezone = settings.timezone || "UTC";
  const dayCount = params.days ?? 7;
  const weeks = Array.from({ length: Math.ceil(dayCount / 7) }, (_, index) =>
    buildWeekGrid(params.events, shiftDayString(params.weekStart, index * 7), timezone),
  );
  const dayColumns = weeks.flatMap((week) => week.days).slice(0, dayCount);
  const resolvedShortfalls =
    params.shortfalls.length > 0
      ? params.shortfalls
      : computeCalendarShortfalls(
          params.events,
          settings,
          params.nowIso ?? new Date().toISOString(),
        );

  const shortfallByDueId = new Map(resolvedShortfalls.map((item) => [item.due_item_id, item]));
  const dueItems: CalendarDueItem[] = [];
  const mutedEvents: CalendarMutedEvent[] = [];
  const allDayEvents = new Map<string, CalendarAllDayEvent>();
  const sessions: CalendarWorkSession[] = [];
  const eventIdByGridId: Record<string, string> = {};
  const taskByDueId: Record<string, CalendarTask> = {};
  const seenDueIds = new Set<string>();

  for (const dayCol of dayColumns) {
    const dayKey = dayCol.dayKey as DayString;

    for (const occurrence of dayCol.allDay) {
      const gridId = occurrence.occurrenceKey;
      if (allDayEvents.has(gridId)) continue;
      eventIdByGridId[gridId] = occurrence.event.id;
      allDayEvents.set(gridId, {
        id: gridId,
        title: occurrence.event.title,
        tone: ownTone(occurrence.event),
        day: wallTimeOf(occurrence.startAt, timezone).day as DayString,
        lastDay: wallTimeOf(new Date(occurrence.endMs - 1).toISOString(), timezone)
          .day as DayString,
      });
    }

    for (const due of dayCol.dueItems) {
      seenDueIds.add(due.id);
      const sf = shortfallByDueId.get(due.id);
      eventIdByGridId[due.id] = due.id;
      dueItems.push({
        id: due.id,
        title: due.title,
        tone: ownTone(due),
        dueDay: dayKey,
        dueTimeLabel: due.all_day ? undefined : formatDueClock(due.due_at, timezone),
        source: due.source_site || undefined,
        href: due.link || undefined,
        linkLabel: due.source_site || undefined,
        completed: due.done_at !== null,
        shortfall: Boolean(sf),
        shortfallMinutes: sf?.missing_minutes,
        shortfallReason: sf?.reason || due.unscheduled_reason || undefined,
      });
    }

    for (const block of dayCol.blocks) {
      const record = block.occurrence.event;
      const gridId = block.occurrence.occurrenceKey;
      eventIdByGridId[gridId] = record.id;
      if (record.kind === "work_session") {
        const attached = record.attached_page_id
          ? {
              id: record.attached_page_id,
              title: params.pagesById[record.attached_page_id]?.title || "Attached page",
            }
          : undefined;
        sessions.push({
          id: gridId,
          title: record.title,
          day: dayKey,
          startMinute: Math.round(block.startMinutes),
          endMinute: Math.round(block.endMinutes),
          actor: record.created_by_kind,
          botName: record.created_by_kind === "bot" ? record.created_by_bot_id || "Bot" : undefined,
          botSeed: record.created_by_bot_id || record.id,
          completed: record.done_at !== null,
          movedNote: record.moved_note || undefined,
          attachedPage: attached,
          dueItemId: record.linked_due_id || undefined,
          place: record.location || undefined,
          tone: ownTone(record),
        });
      } else {
        mutedEvents.push({
          id: gridId,
          title: record.title,
          day: dayKey,
          startMinute: Math.round(block.startMinutes),
          endMinute: Math.round(block.endMinutes),
          calendarName: record.source_site || undefined,
          place: record.location || undefined,
          tone: ownTone(record),
        });
      }
    }
  }

  // Include shortfalls for due items slightly outside the visible week so "What won't fit" is never hidden.
  for (const sf of resolvedShortfalls) {
    if (seenDueIds.has(sf.due_item_id)) continue;
    const dueDay = sf.due_at.slice(0, 10) as DayString;
    eventIdByGridId[sf.due_item_id] = sf.due_item_id;
    dueItems.push({
      id: sf.due_item_id,
      title: sf.title,
      dueDay,
      dueTimeLabel: formatDueClock(sf.due_at, timezone),
      shortfall: true,
      shortfallMinutes: sf.missing_minutes,
      shortfallReason: sf.reason,
      completed: false,
    });
  }

  // Tasks stand with the due items of their day.
  for (const task of params.tasks) {
    if (!task.due) continue;
    const id = taskDueId(task.id);
    taskByDueId[id] = task;
    dueItems.push({
      id,
      title: `${task.key} ${task.title}`,
      dueDay: task.due,
      source: task.place,
      linkLabel: `${task.place}, task`,
    });
  }

  return {
    dueItems,
    events: mutedEvents,
    allDayEvents: [...allDayEvents.values()],
    sessions,
    usableHours: toUsableHoursWindow(settings.usable_hours),
    eventIdByGridId,
    taskByDueId,
  };
}
