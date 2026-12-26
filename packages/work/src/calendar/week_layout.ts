import type {
  CalendarEventRecord,
  CalendarSettingsRecord,
  CalendarShortfall,
} from "./calendar_types";

export interface CalendarOccurrence {
  event: CalendarEventRecord;
  occurrenceKey: string;
  startAt: string;
  endAt: string;
  startMs: number;
  endMs: number;
  allDay: boolean;
  isRecurringInstance: boolean;
}

export interface PositionedCalendarBlock {
  occurrence: CalendarOccurrence;
  dayKey: string;
  startMinutes: number;
  endMinutes: number;
  topPercent: number;
  heightPercent: number;
  column: number;
  columnCount: number;
}

export interface WeekDayColumn {
  dayKey: string;
  weekday: number;
  allDay: CalendarOccurrence[];
  dueItems: CalendarEventRecord[];
  blocks: PositionedCalendarBlock[];
}

export interface WeekGridLayout {
  weekStart: string;
  weekEnd: string;
  timezone: string;
  days: WeekDayColumn[];
}

export interface CalendarFreeSlot {
  dayKey: string;
  startAt: string;
  endAt: string;
  startMs: number;
  endMs: number;
  minutes: number;
}

export interface PhoneDayPlan {
  dayKey: string;
  weekday: number;
  timezone: string;
  allDay: CalendarOccurrence[];
  dueItems: CalendarEventRecord[];
  timed: PositionedCalendarBlock[];
  freeSlots: CalendarFreeSlot[];
  shortfalls: CalendarShortfall[];
}

interface CivilDate {
  year: number;
  month: number;
  day: number;
}

interface LocalDateTime extends CivilDate {
  weekday: number;
  hour: number;
  minute: number;
  second: number;
}

const DOW_INDEX: Readonly<Record<string, number>> = {
  sun: 0,
  mon: 1,
  tue: 2,
  wed: 3,
  thu: 4,
  fri: 5,
  sat: 6,
};

const formatterCache = new Map<string, Intl.DateTimeFormat>();

function getTzFormatter(timezone: string): Intl.DateTimeFormat {
  let formatter = formatterCache.get(timezone);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      weekday: "short",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hourCycle: "h23",
    });
    formatterCache.set(timezone, formatter);
  }
  return formatter;
}

function localPartsOf(ms: number, timezone: string): LocalDateTime {
  const formatter = getTzFormatter(timezone);
  let year = 1970;
  let month = 1;
  let day = 1;
  let weekday = 0;
  let hour = 0;
  let minute = 0;
  let second = 0;
  for (const part of formatter.formatToParts(new Date(ms))) {
    switch (part.type) {
      case "year":
        year = Number(part.value);
        break;
      case "month":
        month = Number(part.value);
        break;
      case "day":
        day = Number(part.value);
        break;
      case "weekday":
        weekday = DOW_INDEX[part.value.slice(0, 3).toLowerCase()] ?? 0;
        break;
      case "hour": {
        const h = Number(part.value);
        hour = h === 24 ? 0 : h;
        break;
      }
      case "minute":
        minute = Number(part.value);
        break;
      case "second":
        second = Number(part.value);
        break;
    }
  }
  return { year, month, day, weekday, hour, minute, second };
}

function formatDayKey(date: CivilDate): string {
  const y = String(date.year).padStart(4, "0");
  const m = String(date.month).padStart(2, "0");
  const d = String(date.day).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function parseDayKey(dayKey: string): CivilDate {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(dayKey.trim());
  if (!match) throw new Error(`Invalid calendar day key "${dayKey}".`);
  return { year: Number(match[1]), month: Number(match[2]), day: Number(match[3]) };
}

function toDayKey(ms: number, timezone: string): string {
  return formatDayKey(localPartsOf(ms, timezone));
}

function addDays(date: CivilDate, deltaDays: number): CivilDate {
  const d = new Date(Date.UTC(date.year, date.month - 1, date.day + deltaDays));
  return { year: d.getUTCFullYear(), month: d.getUTCMonth() + 1, day: d.getUTCDate() };
}

function daysInMonth(year: number, month: number): number {
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

function weekdayOf(date: CivilDate): number {
  return new Date(Date.UTC(date.year, date.month - 1, date.day)).getUTCDay();
}

/** Converts local civil wall-clock time in `timezone` to UTC ms (2-pass offset refinement). */
function localWallToUtcMs(
  year: number,
  month: number,
  day: number,
  hour: number,
  minute: number,
  timezone: string,
  second = 0,
): number {
  const naive = Date.UTC(year, month - 1, day, hour, minute, second, 0);
  const p1 = localPartsOf(naive, timezone);
  const asUtc1 = Date.UTC(p1.year, p1.month - 1, p1.day, p1.hour, p1.minute, p1.second, 0);
  const guess1 = naive - (asUtc1 - naive);
  const p2 = localPartsOf(guess1, timezone);
  const asUtc2 = Date.UTC(p2.year, p2.month - 1, p2.day, p2.hour, p2.minute, p2.second, 0);
  return guess1 - (asUtc2 - naive);
}

function localDayBounds(
  dayKey: string,
  timezone: string,
): {
  dayKey: string;
  weekday: number;
  startMs: number;
  endMs: number;
} {
  const date = parseDayKey(dayKey);
  const next = addDays(date, 1);
  return {
    dayKey: formatDayKey(date),
    weekday: weekdayOf(date),
    startMs: localWallToUtcMs(date.year, date.month, date.day, 0, 0, timezone),
    endMs: localWallToUtcMs(next.year, next.month, next.day, 0, 0, timezone),
  };
}

function parseClockMinutes(clock: string): number | null {
  const match = /^(\d{1,2}):(\d{2})$/.exec(clock.trim());
  if (!match) return null;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (hour === 24 && minute === 0) return 1440;
  if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return null;
  return hour * 60 + minute;
}

function enumerateDayKeysBetween(startMs: number, endMs: number, timezone: string): string[] {
  if (endMs <= startMs) return [];
  const startDate = parseDayKey(toDayKey(startMs, timezone));
  const endDate = parseDayKey(toDayKey(Math.max(startMs, endMs - 1), timezone));
  const keys: string[] = [];
  let cursor = startDate;
  const endStr = formatDayKey(endDate);
  for (let guard = 0; guard < 4000; guard++) {
    const key = formatDayKey(cursor);
    keys.push(key);
    if (key >= endStr) break;
    cursor = addDays(cursor, 1);
  }
  return keys;
}

/**
 * Expands non-trashed events and recurring rules (`daily`, `weekly`, `monthly`) intersecting `[rangeStartIso, rangeEndIso)`.
 * Preserves local wall-clock time-of-day across DST shifts, and leaves out the days a rule skips.
 */
export function expandRecurrences(
  events: readonly CalendarEventRecord[],
  rangeStartIso: string,
  rangeEndIso: string,
  timezone: string,
): CalendarOccurrence[] {
  const rangeStartMs = Date.parse(rangeStartIso);
  const rangeEndMs = Date.parse(rangeEndIso);
  if (
    !Number.isFinite(rangeStartMs) ||
    !Number.isFinite(rangeEndMs) ||
    rangeEndMs <= rangeStartMs
  ) {
    return [];
  }

  const occurrences: CalendarOccurrence[] = [];

  for (const event of events) {
    if (event.trashed_at !== null) continue;
    if (!event.start_at || !event.end_at) continue;

    const baseStartMs = Date.parse(event.start_at);
    const baseEndMs = Date.parse(event.end_at);
    if (!Number.isFinite(baseStartMs) || !Number.isFinite(baseEndMs) || baseEndMs <= baseStartMs) {
      continue;
    }

    const durationMs = baseEndMs - baseStartMs;
    const freq = event.recurrence?.freq;

    if (!freq) {
      if (baseStartMs < rangeEndMs && baseEndMs > rangeStartMs) {
        occurrences.push({
          event,
          occurrenceKey: `${event.id}:${new Date(baseStartMs).toISOString()}`,
          startAt: new Date(baseStartMs).toISOString(),
          endAt: new Date(baseEndMs).toISOString(),
          startMs: baseStartMs,
          endMs: baseEndMs,
          allDay: event.all_day,
          isRecurringInstance: false,
        });
      }
      continue;
    }

    const interval = Math.max(1, Math.floor(event.recurrence.interval ?? 1));
    const untilMs = event.recurrence.until
      ? Date.parse(event.recurrence.until)
      : Number.POSITIVE_INFINITY;
    const effectiveEndMs = Math.min(
      rangeEndMs,
      Number.isFinite(untilMs) ? untilMs + 1 : rangeEndMs,
    );
    if (baseStartMs >= effectiveEndMs) continue;

    const baseLocal = localPartsOf(baseStartMs, timezone);
    const skipped = new Set(event.recurrence.skip);
    const emitIfInRange = (occStartMs: number, index: number) => {
      if (occStartMs < baseStartMs || occStartMs > untilMs) return;
      const occEndMs = occStartMs + durationMs;
      if (occStartMs < rangeEndMs && occEndMs > rangeStartMs) {
        if (skipped.size && skipped.has(toDayKey(occStartMs, timezone))) return;
        const startAt = new Date(occStartMs).toISOString();
        occurrences.push({
          event,
          occurrenceKey: `${event.id}:${startAt}`,
          startAt,
          endAt: new Date(occEndMs).toISOString(),
          startMs: occStartMs,
          endMs: occEndMs,
          allDay: event.all_day,
          isRecurringInstance: index > 0,
        });
      }
    };

    const MAX_STEPS = 4000;
    if (freq === "daily") {
      let step = 0;
      const approxDaysBefore = Math.floor((rangeStartMs - durationMs - baseStartMs) / 86_400_000);
      if (approxDaysBefore > interval) {
        step = Math.max(0, Math.floor(approxDaysBefore / interval) - 1);
      }
      for (let count = 0; count < MAX_STEPS; count++, step++) {
        const target = addDays(baseLocal, step * interval);
        const occStartMs = localWallToUtcMs(
          target.year,
          target.month,
          target.day,
          baseLocal.hour,
          baseLocal.minute,
          timezone,
          baseLocal.second,
        );
        if (occStartMs >= effectiveEndMs) break;
        emitIfInRange(occStartMs, step);
      }
    } else if (freq === "weekly") {
      const weekdays =
        event.recurrence.by_weekday && event.recurrence.by_weekday.length > 0
          ? [...new Set(event.recurrence.by_weekday.map((d) => ((d % 7) + 7) % 7))].sort(
              (a, b) => a - b,
            )
          : [baseLocal.weekday];
      // Anchor Sunday of the base event's week.
      const baseWeekStart = addDays(baseLocal, -baseLocal.weekday);
      let weekIndex = 0;
      const approxWeeksBefore = Math.floor(
        (rangeStartMs - durationMs - baseStartMs) / (7 * 86_400_000),
      );
      if (approxWeeksBefore > interval) {
        weekIndex = Math.max(0, Math.floor(approxWeeksBefore / interval) - 1);
      }
      let instanceIndex = 0;
      for (let count = 0; count < MAX_STEPS; count++, weekIndex++) {
        const weekSunday = addDays(baseWeekStart, weekIndex * interval * 7);
        const weekStartMs = localWallToUtcMs(
          weekSunday.year,
          weekSunday.month,
          weekSunday.day,
          0,
          0,
          timezone,
        );
        if (weekStartMs >= effectiveEndMs) break;
        for (const wd of weekdays) {
          const target = addDays(weekSunday, wd);
          const occStartMs = localWallToUtcMs(
            target.year,
            target.month,
            target.day,
            baseLocal.hour,
            baseLocal.minute,
            timezone,
            baseLocal.second,
          );
          if (occStartMs >= effectiveEndMs) continue;
          emitIfInRange(occStartMs, instanceIndex);
          instanceIndex++;
        }
      }
    } else if (freq === "monthly") {
      for (let step = 0; step < MAX_STEPS; step++) {
        const totalMonths = baseLocal.year * 12 + (baseLocal.month - 1) + step * interval;
        const targetYear = Math.floor(totalMonths / 12);
        const targetMonth = (totalMonths % 12) + 1;
        const targetDay = Math.min(baseLocal.day, daysInMonth(targetYear, targetMonth));
        const occStartMs = localWallToUtcMs(
          targetYear,
          targetMonth,
          targetDay,
          baseLocal.hour,
          baseLocal.minute,
          timezone,
          baseLocal.second,
        );
        if (occStartMs >= effectiveEndMs) break;
        emitIfInRange(occStartMs, step);
      }
    }
  }

  occurrences.sort(
    (a, b) =>
      a.startMs - b.startMs || a.endMs - b.endMs || a.occurrenceKey.localeCompare(b.occurrenceKey),
  );
  return occurrences;
}

export interface TimedPlacementItem {
  occurrence: CalendarOccurrence;
  startMinutes: number;
  endMinutes: number;
}

/**
 * Assigns overlap columns per connected overlap cluster.
 * Touching intervals (`a.endMinutes === b.startMinutes`) do NOT overlap.
 */
export function assignOverlapColumns(
  dayKey: string,
  items: readonly TimedPlacementItem[],
): PositionedCalendarBlock[] {
  if (items.length === 0) return [];

  const sorted = [...items].sort(
    (a, b) =>
      a.startMinutes - b.startMinutes ||
      b.endMinutes - a.endMinutes ||
      a.occurrence.occurrenceKey.localeCompare(b.occurrence.occurrenceKey),
  );

  // Partition into connected overlap clusters.
  const clusters: TimedPlacementItem[][] = [];
  let currentCluster: TimedPlacementItem[] = [];
  let clusterEnd = -Infinity;

  for (const item of sorted) {
    if (currentCluster.length === 0 || item.startMinutes < clusterEnd) {
      currentCluster.push(item);
      clusterEnd = Math.max(clusterEnd, item.endMinutes);
    } else {
      clusters.push(currentCluster);
      currentCluster = [item];
      clusterEnd = item.endMinutes;
    }
  }
  if (currentCluster.length > 0) clusters.push(currentCluster);

  const positioned: PositionedCalendarBlock[] = [];
  for (const cluster of clusters) {
    const columnEnds: number[] = [];
    const assigned: Array<{ item: TimedPlacementItem; column: number }> = [];

    for (const item of cluster) {
      let chosen = -1;
      for (let col = 0; col < columnEnds.length; col++) {
        if (columnEnds[col]! <= item.startMinutes) {
          chosen = col;
          break;
        }
      }
      if (chosen === -1) {
        chosen = columnEnds.length;
        columnEnds.push(item.endMinutes);
      } else {
        columnEnds[chosen] = item.endMinutes;
      }
      assigned.push({ item, column: chosen });
    }

    const columnCount = columnEnds.length;
    for (const { item, column } of assigned) {
      const startMinutes = Math.max(0, Math.min(1440, item.startMinutes));
      const endMinutes = Math.max(startMinutes, Math.min(1440, item.endMinutes));
      positioned.push({
        occurrence: item.occurrence,
        dayKey,
        startMinutes,
        endMinutes,
        topPercent: (startMinutes / 1440) * 100,
        heightPercent: ((endMinutes - startMinutes) / 1440) * 100,
        column,
        columnCount,
      });
    }
  }

  return positioned;
}

function buildDayColumn(
  dayKey: string,
  timezone: string,
  allOccurrences: readonly CalendarOccurrence[],
  dueItems: readonly CalendarEventRecord[],
): WeekDayColumn {
  const bounds = localDayBounds(dayKey, timezone);
  const allDay: CalendarOccurrence[] = [];
  const timedInputs: TimedPlacementItem[] = [];

  for (const occ of allOccurrences) {
    if (occ.endMs <= bounds.startMs || occ.startMs >= bounds.endMs) continue;
    if (occ.allDay) {
      allDay.push(occ);
      continue;
    }
    const clippedStart = Math.max(occ.startMs, bounds.startMs);
    const clippedEnd = Math.min(occ.endMs, bounds.endMs);
    if (clippedEnd <= clippedStart) continue;
    const startMinutes = (clippedStart - bounds.startMs) / 60_000;
    const endMinutes = (clippedEnd - bounds.startMs) / 60_000;
    timedInputs.push({ occurrence: occ, startMinutes, endMinutes });
  }

  const dayDueItems = dueItems.filter((item) => {
    if (item.trashed_at !== null || !item.due_at) return false;
    const dueMs = Date.parse(item.due_at);
    return Number.isFinite(dueMs) && dueMs >= bounds.startMs && dueMs < bounds.endMs;
  });

  return {
    dayKey: bounds.dayKey,
    weekday: bounds.weekday,
    allDay,
    dueItems: dayDueItems,
    blocks: assignOverlapColumns(bounds.dayKey, timedInputs),
  };
}

/** Builds a 7-day desktop week grid starting at `weekStartDayKey` (YYYY-MM-DD or ISO timestamp). */
export function buildWeekGrid(
  events: readonly CalendarEventRecord[],
  weekStart: string,
  timezone: string,
): WeekGridLayout {
  const startDayKey = /^\d{4}-\d{2}-\d{2}$/.test(weekStart.trim())
    ? weekStart.trim()
    : toDayKey(Date.parse(weekStart), timezone);
  const startDate = parseDayKey(startDayKey);
  const dayKeys = Array.from({ length: 7 }, (_, i) => formatDayKey(addDays(startDate, i)));
  const firstBounds = localDayBounds(dayKeys[0]!, timezone);
  const lastBounds = localDayBounds(dayKeys[6]!, timezone);

  const expanded = expandRecurrences(
    events,
    new Date(firstBounds.startMs).toISOString(),
    new Date(lastBounds.endMs).toISOString(),
    timezone,
  );
  const dueItems = events.filter((event) => event.kind === "due_item" && event.trashed_at === null);

  return {
    weekStart: dayKeys[0]!,
    weekEnd: dayKeys[6]!,
    timezone,
    days: dayKeys.map((dayKey) => buildDayColumn(dayKey, timezone, expanded, dueItems)),
  };
}

/**
 * Computes free usable time slots inside `[rangeStartIso, rangeEndIso)` by subtracting
 * non-trashed timed events and work sessions from the owner's configured usable-hour windows.
 */
export function computeUsableFreeSlots(
  events: readonly CalendarEventRecord[],
  settings: CalendarSettingsRecord,
  rangeStartIso: string,
  rangeEndIso: string,
  minMinutes = 15,
): CalendarFreeSlot[] {
  const rangeStartMs = Date.parse(rangeStartIso);
  const rangeEndMs = Date.parse(rangeEndIso);
  if (
    !Number.isFinite(rangeStartMs) ||
    !Number.isFinite(rangeEndMs) ||
    rangeEndMs <= rangeStartMs
  ) {
    return [];
  }

  const occurrences = expandRecurrences(events, rangeStartIso, rangeEndIso, settings.timezone);
  const busy: Array<{ startMs: number; endMs: number }> = [];
  for (const occ of occurrences) {
    if (occ.allDay) continue;
    if (occ.event.kind !== "event" && occ.event.kind !== "work_session") continue;
    busy.push({ startMs: occ.startMs, endMs: occ.endMs });
  }
  busy.sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs);

  // Merge overlapping busy intervals.
  const mergedBusy: Array<{ startMs: number; endMs: number }> = [];
  for (const interval of busy) {
    const prev = mergedBusy[mergedBusy.length - 1];
    if (!prev || interval.startMs > prev.endMs) {
      mergedBusy.push({ ...interval });
    } else {
      prev.endMs = Math.max(prev.endMs, interval.endMs);
    }
  }

  const dayKeys = enumerateDayKeysBetween(rangeStartMs, rangeEndMs, settings.timezone);
  const slots: CalendarFreeSlot[] = [];

  for (const dayKey of dayKeys) {
    const date = parseDayKey(dayKey);
    const weekday = weekdayOf(date);
    const windows = settings.usable_hours.filter((w) => w.day === weekday);

    for (const window of windows) {
      const startMin = parseClockMinutes(window.start);
      const endMin = parseClockMinutes(window.end);
      if (startMin === null || endMin === null || endMin <= startMin) continue;

      const winStartMs = Math.max(
        rangeStartMs,
        localWallToUtcMs(
          date.year,
          date.month,
          date.day,
          Math.floor(startMin / 60),
          startMin % 60,
          settings.timezone,
        ),
      );
      const endDate = endMin === 1440 ? addDays(date, 1) : date;
      const winEndMs = Math.min(
        rangeEndMs,
        localWallToUtcMs(
          endDate.year,
          endDate.month,
          endDate.day,
          endMin === 1440 ? 0 : Math.floor(endMin / 60),
          endMin === 1440 ? 0 : endMin % 60,
          settings.timezone,
        ),
      );
      if (winEndMs <= winStartMs) continue;

      let cursor = winStartMs;
      for (const block of mergedBusy) {
        if (block.endMs <= cursor) continue;
        if (block.startMs >= winEndMs) break;
        if (block.startMs > cursor) {
          const minutes = Math.floor((block.startMs - cursor) / 60_000);
          if (minutes >= minMinutes) {
            slots.push({
              dayKey,
              startAt: new Date(cursor).toISOString(),
              endAt: new Date(block.startMs).toISOString(),
              startMs: cursor,
              endMs: block.startMs,
              minutes,
            });
          }
        }
        cursor = Math.max(cursor, block.endMs);
        if (cursor >= winEndMs) break;
      }

      if (cursor < winEndMs) {
        const minutes = Math.floor((winEndMs - cursor) / 60_000);
        if (minutes >= minMinutes) {
          slots.push({
            dayKey,
            startAt: new Date(cursor).toISOString(),
            endAt: new Date(winEndMs).toISOString(),
            startMs: cursor,
            endMs: winEndMs,
            minutes,
          });
        }
      }
    }
  }

  slots.sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs);
  return slots;
}

/**
 * Computes due-item shortfalls matching the server algorithm:
 * Earliest-Deadline-First (EDF) across incomplete due items with estimated minutes, subtracting
 * linked work session minutes and comparing remaining demand against cumulative usable free slots.
 */
export function computeCalendarShortfalls(
  events: readonly CalendarEventRecord[],
  settings: CalendarSettingsRecord,
  nowIso: string,
): CalendarShortfall[] {
  const nowMs = Date.parse(nowIso);
  if (!Number.isFinite(nowMs)) return [];

  const active = events.filter((event) => event.trashed_at === null);
  const dueItems = active
    .filter(
      (event) =>
        event.kind === "due_item" &&
        event.done_at === null &&
        event.estimated_minutes > 0 &&
        Boolean(event.due_at),
    )
    .map((event) => ({ event, dueMs: Date.parse(event.due_at!) }))
    .filter((entry) => Number.isFinite(entry.dueMs))
    .sort((a, b) => a.dueMs - b.dueMs || a.event.id.localeCompare(b.event.id));

  if (dueItems.length === 0) return [];

  // Group linked work_sessions per due_item so overlapping sessions are clipped to due_at and merged
  // without double-counting planned_minutes (matching server CalculateShortfalls).
  const sessionsByDueId = new Map<string, Array<{ startMs: number; endMs: number }>>();
  for (const event of active) {
    if (event.kind !== "work_session" || !event.linked_due_id || event.done_at !== null) continue;
    if (!event.start_at || !event.end_at) continue;
    const s = Date.parse(event.start_at);
    const e = Date.parse(event.end_at);
    if (!Number.isFinite(s) || !Number.isFinite(e) || e <= s) continue;
    const list = sessionsByDueId.get(event.linked_due_id);
    if (list) list.push({ startMs: s, endMs: e });
    else sessionsByDueId.set(event.linked_due_id, [{ startMs: s, endMs: e }]);
  }

  const plannedMinutesForDue = (dueId: string, dueMs: number): number => {
    const raw = sessionsByDueId.get(dueId);
    if (!raw || raw.length === 0) return 0;
    const clipped = raw
      .map((iv) => ({ startMs: iv.startMs, endMs: Math.min(iv.endMs, dueMs) }))
      .filter((iv) => iv.endMs > iv.startMs)
      .sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs);
    const merged: Array<{ startMs: number; endMs: number }> = [];
    for (const iv of clipped) {
      const prev = merged[merged.length - 1];
      if (!prev || iv.startMs > prev.endMs) merged.push({ ...iv });
      else prev.endMs = Math.max(prev.endMs, iv.endMs);
    }
    return merged.reduce((sum, iv) => sum + Math.floor((iv.endMs - iv.startMs) / 60_000), 0);
  };

  const maxDueMs = dueItems[dueItems.length - 1]!.dueMs;
  const freeSlots =
    maxDueMs > nowMs
      ? computeUsableFreeSlots(active, settings, nowIso, new Date(maxDueMs).toISOString(), 15)
      : [];

  // Track remaining usable minutes per slot so earlier deadlines claim capacity first.
  const slotPool = freeSlots.map((slot) => ({
    startMs: slot.startMs,
    endMs: slot.endMs,
    remainingMinutes: slot.minutes,
  }));

  const shortfalls: CalendarShortfall[] = [];

  for (const { event, dueMs } of dueItems) {
    const plannedMinutes = plannedMinutesForDue(event.id, dueMs);
    const remainingNeeded = Math.max(0, event.estimated_minutes - plannedMinutes);
    if (remainingNeeded === 0) continue;

    if (dueMs <= nowMs) {
      shortfalls.push({
        due_item_id: event.id,
        title: event.title,
        due_at: event.due_at!,
        estimated_minutes: event.estimated_minutes,
        planned_minutes: plannedMinutes,
        missing_minutes: remainingNeeded,
        reason: "Due time has already passed.",
      });
      continue;
    }

    // Calculate available minutes across slots before dueMs and claim in chronological order.
    let availableBeforeDue = 0;
    const eligibleSlots: Array<{ index: number; usable: number }> = [];
    for (let i = 0; i < slotPool.length; i++) {
      const slot = slotPool[i]!;
      if (slot.startMs >= dueMs || slot.remainingMinutes <= 0) continue;
      const clippedEnd = Math.min(slot.endMs, dueMs);
      const maxForSlot = Math.floor((clippedEnd - slot.startMs) / 60_000);
      const usable = Math.min(slot.remainingMinutes, Math.max(0, maxForSlot));
      if (usable > 0) {
        availableBeforeDue += usable;
        eligibleSlots.push({ index: i, usable });
      }
    }

    let toClaim = Math.min(remainingNeeded, availableBeforeDue);
    for (const { index, usable } of eligibleSlots) {
      if (toClaim <= 0) break;
      const take = Math.min(toClaim, usable);
      slotPool[index]!.remainingMinutes -= take;
      toClaim -= take;
    }

    if (remainingNeeded > availableBeforeDue) {
      const missing = remainingNeeded - availableBeforeDue;
      shortfalls.push({
        due_item_id: event.id,
        title: event.title,
        due_at: event.due_at!,
        estimated_minutes: event.estimated_minutes,
        planned_minutes: plannedMinutes,
        missing_minutes: missing,
        reason:
          availableBeforeDue === 0
            ? "No usable hours left before this deadline."
            : `Only ${availableBeforeDue} usable minutes available before this deadline.`,
      });
    }
  }

  return shortfalls;
}

/** Builds a mobile single-day vertical plan including overlap-laid-out blocks, free slots, and shortfalls. */
export function buildPhoneDayPlan(
  events: readonly CalendarEventRecord[],
  settings: CalendarSettingsRecord,
  dayKey: string,
  nowIso?: string,
): PhoneDayPlan {
  const normalizedDay = /^\d{4}-\d{2}-\d{2}$/.test(dayKey.trim())
    ? dayKey.trim()
    : toDayKey(Date.parse(dayKey), settings.timezone);
  const bounds = localDayBounds(normalizedDay, settings.timezone);
  const startIso = new Date(bounds.startMs).toISOString();
  const endIso = new Date(bounds.endMs).toISOString();

  const expanded = expandRecurrences(events, startIso, endIso, settings.timezone);
  const dueItems = events.filter((event) => event.kind === "due_item" && event.trashed_at === null);
  const column = buildDayColumn(bounds.dayKey, settings.timezone, expanded, dueItems);
  const freeSlots = computeUsableFreeSlots(events, settings, startIso, endIso, 15);
  const shortfalls = computeCalendarShortfalls(events, settings, nowIso ?? startIso);

  return {
    dayKey: column.dayKey,
    weekday: column.weekday,
    timezone: settings.timezone,
    allDay: column.allDay,
    dueItems: column.dueItems,
    timed: column.blocks,
    freeSlots,
    shortfalls,
  };
}

/** The moment a day and a clock time ("09:30") mean in the calendar's timezone. */
export function wallTimeToIso(dayKey: string, clock: string, timezone: string): string {
  const minutes = parseClockMinutes(clock) ?? 0;
  const day = parseDayKey(dayKey);
  return new Date(
    localWallToUtcMs(
      day.year,
      day.month,
      day.day,
      Math.floor(minutes / 60),
      minutes % 60,
      timezone,
    ),
  ).toISOString();
}

/** The day and the clock time a moment has in the calendar's timezone. */
export function wallTimeOf(iso: string, timezone: string): { day: string; clock: string } {
  const parts = localPartsOf(Date.parse(iso), timezone);
  const two = (value: number) => String(value).padStart(2, "0");
  return { day: formatDayKey(parts), clock: `${two(parts.hour)}:${two(parts.minute)}` };
}
