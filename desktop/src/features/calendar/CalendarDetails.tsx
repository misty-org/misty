import { shortfallDueItems, type DayString } from "@misty-ui/desktop";
import type { CalendarGridViewData } from "./calendarGridAdapter";
import { useCalendarStore } from "./calendarStore";
import type { CalendarPageProps, CalendarTask } from "./calendarTasks";
import { CalendarSearch } from "./CalendarSearch";
import { CalendarAttachedPage, CalendarOverview } from "./CalendarSidePanel";

/** What the calendar's panel shows while nothing is open: what a search finds, or what needs a look. */
export function CalendarDetails({
  query,
  timezone,
  tasks,
  dueItems,
  go,
  onOpenTask,
  onOpen,
  onOpenFound,
}: {
  query: string;
  timezone: string;
  tasks: readonly CalendarTask[];
  dueItems: CalendarGridViewData["dueItems"];
  go(day: DayString): void;
  onOpenTask(taskId: string): void;
  /** Opens what is drawn on the calendar under this ID. */
  onOpen(gridId: string): void;
  onOpenFound(eventId: string): void;
}) {
  const suggestions = useCalendarStore((state) => state.suggestions);
  const changes = useCalendarStore((state) => state.changes);
  const saving = useCalendarStore((state) => state.saving);
  const acceptSuggestion = useCalendarStore((state) => state.acceptSuggestion);
  const declineSuggestion = useCalendarStore((state) => state.declineSuggestion);
  const undoChange = useCalendarStore((state) => state.undoChange);
  if (query.trim())
    return (
      <CalendarSearch
        query={query}
        timezone={timezone}
        tasks={tasks}
        onJump={(day) => go(day)}
        onOpenTask={(task) => {
          if (task.due) go(task.due);
          onOpenTask(task.id);
        }}
        onOpen={({ record, day }) => {
          go(day);
          onOpenFound(record.id);
        }}
      />
    );
  return (
    <CalendarOverview
      shortfalls={shortfallDueItems(dueItems)}
      suggestions={suggestions}
      changes={changes}
      saving={saving}
      onOpenDue={(item) => {
        go(item.dueDay);
        onOpen(item.id);
      }}
      onAccept={acceptSuggestion}
      onDecline={declineSuggestion}
      onUndo={undoChange}
    />
  );
}

/** The page that is attached to the open item. */
export function CalendarOpenPage({
  pageId,
  spaces,
}: { pageId: string } & Pick<CalendarPageProps, "spaces">) {
  const page = useCalendarStore((state) => state.pagesById[pageId]);
  const loading = useCalendarStore((state) => state.pageLoading);
  const error = useCalendarStore((state) => state.pageError);
  const saving = useCalendarStore((state) => state.saving);
  const addPageToLibrary = useCalendarStore((state) => state.addPageToLibrary);
  return (
    <CalendarAttachedPage
      page={page ?? null}
      loading={loading}
      error={error}
      spaces={spaces}
      saving={saving}
      onAddToLibrary={addPageToLibrary}
    />
  );
}
