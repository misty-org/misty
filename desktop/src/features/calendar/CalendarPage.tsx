import { useEffect, useMemo, useState } from "react";
import {
  Calendar as CalendarIcon,
  ChevronLeft,
  ChevronRight,
  Plus,
  RefreshCw,
  SlidersHorizontal,
} from "lucide-react";
import {
  ActionBar,
  CalendarWeekGrid,
  ErrorState,
  FramedBar,
  FramedPage,
  PaneLoading,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
} from "@misty/ui";
import type { CalendarEventRecord } from "@misty/work/calendar/calendar_types";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces";
import { CalendarEventDialog } from "./CalendarEventDialog";
import { CalendarSettingsDialog } from "./CalendarSettingsDialog";
import { CalendarSidePanel } from "./CalendarSidePanel";
import {
  buildCalendarGridView,
  shiftDayString,
  startOfWeekDayString,
} from "./calendar_grid_adapter";
import { useCalendarStore } from "./calendar_store";

export function CalendarPage() {
  const { user } = useAuth();
  const currentUserId = user?.id ?? "";
  const storeSpaces = useSpacesStore((state) => state.spaces);

  const weekStart = useCalendarStore((state) => state.weekStart);
  const settings = useCalendarStore((state) => state.settings);
  const events = useCalendarStore((state) => state.events);
  const assignedTasks = useCalendarStore((state) => state.assignedTasks);
  const suggestions = useCalendarStore((state) => state.suggestions);
  const changes = useCalendarStore((state) => state.changes);
  const shortfalls = useCalendarStore((state) => state.shortfalls);
  const pagesById = useCalendarStore((state) => state.pagesById);
  const selectedItem = useCalendarStore((state) => state.selectedItem);
  const selectedPageId = useCalendarStore((state) => state.selectedPageId);
  const pageLoading = useCalendarStore((state) => state.pageLoading);
  const pageError = useCalendarStore((state) => state.pageError);
  const loading = useCalendarStore((state) => state.loading);
  const saving = useCalendarStore((state) => state.saving);
  const error = useCalendarStore((state) => state.error);

  const setWeekStart = useCalendarStore((state) => state.setWeekStart);
  const loadWeek = useCalendarStore((state) => state.loadWeek);
  const updateSettings = useCalendarStore((state) => state.updateSettings);
  const createEvent = useCalendarStore((state) => state.createEvent);
  const updateEvent = useCalendarStore((state) => state.updateEvent);
  const toggleSessionComplete = useCalendarStore((state) => state.toggleSessionComplete);
  const trashEvent = useCalendarStore((state) => state.trashEvent);
  const acceptSuggestion = useCalendarStore((state) => state.acceptSuggestion);
  const declineSuggestion = useCalendarStore((state) => state.declineSuggestion);
  const undoChange = useCalendarStore((state) => state.undoChange);
  const openAttachedPage = useCalendarStore((state) => state.openAttachedPage);
  const closeAttachedPage = useCalendarStore((state) => state.closeAttachedPage);
  const addPageToLibrary = useCalendarStore((state) => state.addPageToLibrary);
  const selectEvent = useCalendarStore((state) => state.selectEvent);
  const selectAssignedTask = useCalendarStore((state) => state.selectAssignedTask);

  const [settingsOpen, setSettingsOpen] = useState(false);
  const [eventDialogOpen, setEventDialogOpen] = useState(false);
  const [editingEvent, setEditingEvent] = useState<CalendarEventRecord | null>(null);

  const spacesKey = storeSpaces.map((space) => `${space.id}\0${space.name}`).join("\n");
  const spaceSummaries = useMemo(
    () =>
      spacesKey
        ? spacesKey.split("\n").map((entry) => {
            const [id = "", name = ""] = entry.split("\0");
            return { id, name };
          })
        : [],
    [spacesKey],
  );

  useEffect(() => {
    void loadWeek(spaceSummaries, currentUserId);
  }, [weekStart, loadWeek, spaceSummaries, currentUserId]);

  const grid = useMemo(
    () =>
      buildCalendarGridView({
        weekStart,
        events,
        settings,
        shortfalls,
        assignedTasks,
        pagesById,
      }),
    [weekStart, events, settings, shortfalls, assignedTasks, pagesById],
  );

  const openEditForGridId = (gridId: string) => {
    const eventId = grid.eventIdByGridId[gridId] ?? gridId;
    const record = events.find((item) => item.id === eventId);
    if (!record) return;
    setEditingEvent(record);
    setEventDialogOpen(true);
  };

  const selectedPage = selectedPageId ? (pagesById[selectedPageId] ?? null) : null;

  const toolbar = (
    <FramedBar
      start={
        <Text size="page" weight="semibold" tone="bright">
          Calendar
        </Text>
      }
    >
      <ActionBar
        label="Calendar actions"
        width="content"
        items={[
          {
            id: "prev-week",
            label: "Previous week",
            icon: ChevronLeft,
            priority: 3,
            group: "nav",
            onSelect: () => setWeekStart(shiftDayString(weekStart, -7)),
          },
          {
            id: "today",
            label: "Today",
            icon: CalendarIcon,
            priority: 3,
            group: "nav",
            onSelect: () => setWeekStart(startOfWeekDayString()),
          },
          {
            id: "next-week",
            label: "Next week",
            icon: ChevronRight,
            priority: 3,
            group: "nav",
            onSelect: () => setWeekStart(shiftDayString(weekStart, 7)),
          },
          {
            id: "refresh",
            label: "Refresh calendar",
            icon: RefreshCw,
            priority: 1,
            group: "tools",
            onSelect: () => void loadWeek(spaceSummaries, currentUserId),
          },
          {
            id: "usable-hours",
            label: "Usable hours",
            icon: SlidersHorizontal,
            priority: 2,
            group: "tools",
            onSelect: () => setSettingsOpen(true),
          },
          {
            id: "add-item",
            label: "Add event or session",
            icon: Plus,
            priority: 4,
            group: "tools",
            variant: "primary",
            onSelect: () => {
              setEditingEvent(null);
              setEventDialogOpen(true);
            },
          },
        ]}
      />
    </FramedBar>
  );

  return (
    <FramedPage toolbar={toolbar}>
      <div className="flex h-full min-h-0 flex-1 overflow-hidden">
        <SplitPanes
          direction="horizontal"
          autoSaveId="misty-calendar-split"
          className="h-full min-h-0 overflow-hidden"
        >
          <SplitPane defaultSize={70} minSize={45} className="h-full min-h-0 overflow-hidden">
            <div className="flex h-full min-h-0 flex-col overflow-hidden p-3">
              {error ? (
                <ErrorState
                  title="Calendar couldn't load"
                  line={error}
                  action={{
                    label: "Try again",
                    onClick: () => void loadWeek(spaceSummaries, currentUserId),
                  }}
                />
              ) : loading && events.length === 0 && !settings ? (
                <PaneLoading label="Calendar" />
              ) : (
                <CalendarWeekGrid
                  weekStart={weekStart}
                  onWeekChange={(nextDay) => setWeekStart(nextDay)}
                  dueItems={grid.dueItems}
                  events={grid.events}
                  sessions={grid.sessions}
                  usableHours={grid.usableHours}
                  startHour={grid.startHour}
                  endHour={grid.endHour}
                  onOpenDueItem={(item) => {
                    const assigned = grid.assignedTaskByDueId[item.id];
                    if (assigned) {
                      selectAssignedTask(assigned);
                      return;
                    }
                    const eventId = grid.eventIdByGridId[item.id] ?? item.id;
                    selectEvent(eventId);
                  }}
                  onOpenEvent={(item) => {
                    const eventId = grid.eventIdByGridId[item.id] ?? item.id;
                    selectEvent(eventId);
                  }}
                  onSelectSession={(session) => {
                    const eventId = grid.eventIdByGridId[session.id] ?? session.id;
                    selectEvent(eventId);
                  }}
                  onToggleSessionComplete={(gridId, completed) => {
                    const eventId = grid.eventIdByGridId[gridId] ?? gridId;
                    void toggleSessionComplete(eventId, completed);
                  }}
                  onMoveSession={(session) => openEditForGridId(session.id)}
                  onOpenAttachedPage={(page) => void openAttachedPage(page.id)}
                  className="h-full min-h-0"
                />
              )}
            </div>
          </SplitPane>

          <SplitHandle direction="horizontal" label="Resize calendar details" seam />

          <SplitPane
            defaultSize={30}
            minSize={24}
            maxSize={45}
            className="h-full min-h-0 overflow-hidden"
          >
            <CalendarSidePanel
              selectedItem={selectedItem}
              events={events}
              suggestions={suggestions}
              changes={changes}
              selectedPage={selectedPage}
              pageLoading={pageLoading}
              pageError={pageError}
              spaces={spaceSummaries}
              saving={saving}
              onEditEvent={(event) => {
                setEditingEvent(event);
                setEventDialogOpen(true);
              }}
              onToggleComplete={toggleSessionComplete}
              onTrashEvent={trashEvent}
              onOpenPage={openAttachedPage}
              onClosePage={closeAttachedPage}
              onAddPageToLibrary={async (pageId, spaceId, name) => {
                await addPageToLibrary(pageId, spaceId, name);
              }}
              onAcceptSuggestion={acceptSuggestion}
              onDeclineSuggestion={declineSuggestion}
              onUndoChange={undoChange}
            />
          </SplitPane>
        </SplitPanes>
      </div>

      <CalendarSettingsDialog
        open={settingsOpen}
        settings={settings}
        saving={saving}
        onClose={() => setSettingsOpen(false)}
        onSave={async (input) => {
          await updateSettings(input);
        }}
      />

      <CalendarEventDialog
        open={eventDialogOpen}
        defaultDay={weekStart}
        timezone={settings?.timezone || "UTC"}
        editingEvent={editingEvent}
        saving={saving}
        onClose={() => {
          setEventDialogOpen(false);
          setEditingEvent(null);
        }}
        onCreate={async (input) => {
          await createEvent(input);
        }}
        onUpdate={async (eventId, input) => {
          await updateEvent(eventId, input);
        }}
      />
    </FramedPage>
  );
}
