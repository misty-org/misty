import { useEffect, useMemo, useState } from "react";
import { CalendarDays, ListTodo } from "lucide-react";
import {
  EmptyState,
  ListRow,
  PaneLoading,
  TagDot,
  formatClock,
  dayDate,
  parseDateQuery,
  serverNow,
  type DayString,
} from "@misty-ui/desktop";
import type { CalendarEventRecord } from "@misty/work/calendar/calendarTypes";
import { expandRecurrences, wallTimeOf } from "@misty/work/calendar/weekLayout";
import { errorText } from "@/shared/lib/format";
import { calendarAPI } from "./api/calendarApi";
import { calendarKinds, kindOf } from "./calendarKinds";
import { minutesOf } from "./calendarItemFields";
import type { CalendarTask } from "./calendarTasks";

export type CalendarFound = { record: CalendarEventRecord; day: DayString };

const DAY_MS = 86_400_000;
const dayFormat = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  month: "short",
  day: "numeric",
  year: "numeric",
});

/** The time of an item a search shows: for one that repeats, its next time from now, or its last. */
function shownAt(record: CalendarEventRecord, now: number, timezone: string): string | null {
  if (!record.recurrence?.freq) return record.start_at ?? record.due_at;
  const range = (from: number, to: number) =>
    expandRecurrences([record], new Date(from).toISOString(), new Date(to).toISOString(), timezone);
  return (
    range(now, now + 366 * DAY_MS)[0]?.startAt ??
    range(now - 366 * DAY_MS, now).at(-1)?.startAt ??
    record.start_at
  );
}

/**
 * Tasks, items, and date jumps matching the typed query. Items are searched across their title and
 * note a year either side of today, closest-to-now first.
 */
export function CalendarSearch(props: {
  query: string;
  timezone: string;
  tasks: readonly CalendarTask[];
  onJump?: (day: DayString) => void;
  onOpen: (found: CalendarFound) => void;
  onOpenTask: (task: CalendarTask) => void;
}) {
  const [now] = useState(() => serverNow());
  const [events, setEvents] = useState<readonly CalendarEventRecord[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    calendarAPI
      .readRange({
        from: new Date(now - 366 * DAY_MS).toISOString(),
        to: new Date(now + 366 * DAY_MS).toISOString(),
      })
      .then(
        (range) => current && setEvents(range.events ?? []),
        (reason: unknown) => current && setError(errorText(reason)),
      );
    return () => {
      current = false;
    };
  }, [now]);

  const words = props.query.trim().toLowerCase();
  const parsedDay = useMemo(
    () => (props.onJump ? parseDateQuery(props.query, { now: new Date(now) }) : null),
    [props.query, props.onJump, now],
  );
  const found = useMemo(
    () =>
      (events ?? [])
        .filter((record) => `${record.title}\n${record.note}`.toLowerCase().includes(words))
        .flatMap((record) => {
          const at = shownAt(record, now, props.timezone);
          return at ? [{ record, at: Date.parse(at), wall: wallTimeOf(at, props.timezone) }] : [];
        })
        .sort((a, b) => Math.abs(a.at - now) - Math.abs(b.at - now))
        .slice(0, 30),
    [events, words, now, props.timezone],
  );

  const tasks = props.tasks
    .filter((task) => `${task.key} ${task.title}`.toLowerCase().includes(words))
    .slice(0, 10);

  const jumpRow =
    parsedDay && props.onJump ? (
      <ListRow
        label={`Go to ${dayFormat.format(dayDate(parsedDay))}`}
        leading={CalendarDays}
        description="Jump to this day"
        onOpen={() => props.onJump?.(parsedDay)}
      />
    ) : null;

  if (error && !jumpRow)
    return <EmptyState inline explain title="Search didn't work" line={error} />;
  if (!events && !jumpRow) return <PaneLoading label="Search" inline />;
  if (!jumpRow && !found.length && !tasks.length)
    return <EmptyState inline title="Nothing found" />;
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto py-1">
      {jumpRow}
      {tasks.map((task) => (
        <ListRow
          key={task.id}
          label={`${task.key} ${task.title}`}
          leading={ListTodo}
          description={task.due ? `Due ${dayFormat.format(dayDate(task.due))}` : "No due date"}
          onOpen={() => props.onOpenTask(task)}
        />
      ))}
      {found.map(({ record, wall }) => {
        const kind = calendarKinds[kindOf(record.kind, record.created_by_kind === "bot")];
        const day = dayFormat.format(dayDate(wall.day));
        return (
          <ListRow
            key={record.id}
            label={record.title}
            leading={<TagDot shape="square" color={kind.color} label={kind.label} />}
            description={record.all_day ? day : `${day}, ${formatClock(minutesOf(wall.clock))}`}
            onOpen={() => props.onOpen({ record, day: wall.day as DayString })}
          />
        );
      })}
      {!events && jumpRow ? <PaneLoading label="Search" inline /> : null}
    </div>
  );
}
