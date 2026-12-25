import { useEffect, useMemo, useRef, useState } from "react";
import { PanelLeft, Search, SquarePen } from "lucide-react";
import {
  CalendarMonthGrid,
  CalendarWeekGrid,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  PaneLoading,
  Text,
  dayDate,
  notify,
  shortfallDueItems,
  type DayString,
} from "@misty/ui";
import type { CalendarEventRecord } from "@misty/work/calendar/calendar_types";
import { wallTimeOf } from "@misty/work/calendar/week_layout";
import { useAuth } from "@/features/account";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { CalendarAssignedTask } from "./CalendarAssignedTask";
import { CalendarBar } from "./CalendarBar";
import { CalendarDetailsBar } from "./CalendarDetailsBar";
import { CalendarItemEditor, CalendarItemHeader } from "./CalendarItemEditor";
import { CalendarItemPopover } from "./CalendarItemPopover";
import { calendarKeys } from "./calendar_keys";
import { draftId, gridIdOf, shownCalendarItems, spaceTaskPrefix } from "./calendar_shown_items";
import { CalendarSearch } from "./CalendarSearch";
import { CalendarSettingsDialog } from "./CalendarSettingsDialog";
import { CalendarAttachedPage, CalendarOverview, failed } from "./CalendarSidePanel";
import { CalendarSidebar } from "./CalendarSidebar";
import {
  DEFAULT_CALENDAR_SETTINGS,
  buildCalendarGridView,
  shiftDayString,
  startOfWeekDayString,
  toDayString,
} from "./calendar_grid_adapter";
import {
  changedFields,
  createInput,
  draftFields,
  fieldsOf,
  minutesOf,
  updateInput,
  type CalendarItemFields,
} from "./calendar_item_fields";
import { useCalendarStore } from "./calendar_store";
import { rangeOf, useCalendarLook, type CalendarLook } from "./calendar_view";
import { useSpaceSummaries } from "./use_space_summaries";

const monthFormat = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });

export function CalendarPage() {
  const { user } = useAuth();
  const currentUserId = user?.id ?? "";
  const spaceSummaries = useSpaceSummaries();

  const storedDay = useCalendarStore((state) => state.day);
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

  const setDay = useCalendarStore((state) => state.setDay);
  const setRange = useCalendarStore((state) => state.setRange);
  const loadWeek = useCalendarStore((state) => state.loadWeek);
  const updateSettings = useCalendarStore((state) => state.updateSettings);
  const createEvent = useCalendarStore((state) => state.createEvent);
  const patchEvent = useCalendarStore((state) => state.patchEvent);
  const toggleSessionComplete = useCalendarStore((state) => state.toggleSessionComplete);
  const trashEvent = useCalendarStore((state) => state.trashEvent);
  const restoreEvent = useCalendarStore((state) => state.restoreEvent);
  const acceptSuggestion = useCalendarStore((state) => state.acceptSuggestion);
  const declineSuggestion = useCalendarStore((state) => state.declineSuggestion);
  const undoChange = useCalendarStore((state) => state.undoChange);
  const openAttachedPage = useCalendarStore((state) => state.openAttachedPage);
  const closeAttachedPage = useCalendarStore((state) => state.closeAttachedPage);
  const addPageToLibrary = useCalendarStore((state) => state.addPageToLibrary);
  const selectEvent = useCalendarStore((state) => state.selectEvent);
  const selectAssignedTask = useCalendarStore((state) => state.selectAssignedTask);

  const [look, changeLook] = useCalendarLook();
  const [settingsOpen, setSettingsOpen] = useState(false);
  // The occurrence pressed on the calendar, apart from the item it belongs to.
  const [pressedId, setPressedId] = useState("");
  const [draft, setDraft] = useState<CalendarItemFields | null>(null);
  const [query, setQuery] = useState("");
  const root = useRef<HTMLDivElement>(null);
  const searchBox = useRef<HTMLInputElement>(null);

  const timezone = settings?.timezone || DEFAULT_CALENDAR_SETTINGS.timezone;
  const today = wallTimeOf(new Date().toISOString(), timezone).day as DayString;
  const [firstDay] = useState<DayString>(() => {
    const { weekStart } = useCalendarStore.getState();
    return weekStart === startOfWeekDayString() ? toDayString(new Date()) : weekStart;
  });
  const day = storedDay ?? firstDay;
  const range = rangeOf(look, day);
  const month = look.view === "month";

  useEffect(() => {
    setRange(range.from, range.days);
    void loadWeek(spaceSummaries, currentUserId);
  }, [range.from, range.days, setRange, loadWeek, spaceSummaries, currentUserId]);

  // The keys work as soon as the calendar opens, unless the person is already typing elsewhere.
  useEffect(() => {
    if (document.activeElement === document.body) root.current?.focus({ preventScroll: true });
  }, []);

  const grid = useMemo(
    () =>
      buildCalendarGridView({
        weekStart: range.from,
        days: range.days,
        events,
        settings,
        shortfalls,
        assignedTasks,
        pagesById,
      }),
    [range.from, range.days, events, settings, shortfalls, assignedTasks, pagesById],
  );

  const record =
    !draft && selectedItem?.kind === "event"
      ? (events.find((item) => item.id === selectedItem.eventId) ?? null)
      : null;
  const task = !draft && selectedItem?.kind === "assigned_task" ? selectedItem.task : null;
  const fields = draft ?? (record ? fieldsOf(record, timezone) : null);
  const somethingOpen = Boolean(fields || task || selectedPageId);
  const selectedId = draft
    ? draftId
    : task
      ? `${spaceTaskPrefix}${task.id}`
      : record
        ? gridIdOf(grid, record.id, pressedId)
        : "";

  const close = () => {
    setDraft(null);
    setPressedId("");
    selectEvent(null);
    closeAttachedPage();
    root.current?.focus({ preventScroll: true });
  };
  // A page opens over the item it belongs to, so closing it goes back to that item.
  const closeTop = selectedPageId ? closeAttachedPage : close;
  const go = (next: DayString, view: Partial<CalendarLook> = {}) => {
    setDay(next);
    if (Object.keys(view).length) changeLook(view);
  };
  const open = (gridId: string) => {
    setDraft(null);
    setPressedId(gridId);
    closeAttachedPage();
    const assigned = grid.assignedTaskByDueId[gridId];
    if (assigned) selectAssignedTask(assigned);
    else selectEvent(grid.eventIdByGridId[gridId] ?? gridId);
  };
  const startDraft = (at: DayString, minute: number | null, kind?: CalendarItemFields["kind"]) => {
    setPressedId("");
    selectEvent(null);
    closeAttachedPage();
    setDraft(draftFields(at, minute, kind));
  };
  const addNew = () => {
    const visible = today >= range.from && today < shiftDayString(range.from, range.days);
    const at = visible && !month ? today : day;
    const now = minutesOf(wallTimeOf(new Date().toISOString(), timezone).clock);
    startDraft(at, at === today ? Math.min(Math.ceil(now / 30) * 30, 23 * 60) : 10 * 60);
  };
  const search = () => {
    changeLook({ panel: true });
    close();
    requestAnimationFrame(() => searchBox.current?.focus());
  };

  const change = (patch: Partial<CalendarItemFields>) => {
    if (draft) {
      setDraft(changedFields(draft, patch));
      return;
    }
    if (!record || !fields) return;
    const input = updateInput(fields, changedFields(fields, patch), timezone);
    if (Object.keys(input).length) patchEvent(record.id, input).catch(failed);
  };
  const saveDraft = () => {
    if (!draft || !draft.title.trim() || saving) return;
    createEvent(createInput(draft, timezone)).then(() => setDraft(null), failed);
  };
  const duplicate = (item: CalendarEventRecord) =>
    void createEvent(createInput(fieldsOf(item, timezone), timezone)).catch(failed);
  const remove = (item: CalendarEventRecord) =>
    trashEvent(item.id).then(
      () =>
        notify({
          message: `Deleted ${item.title}`,
          action: { label: "Undo", onSelect: () => void restoreEvent(item.id).catch(failed) },
        }),
      failed,
    );

  const onKeyDown = calendarKeys({
    go,
    look,
    day,
    today,
    onNew: addNew,
    onSearch: search,
    onClose: somethingOpen ? closeTop : undefined,
  });

  const isHidden = (id: CalendarLook["hidden"][number]) => look.hidden.includes(id);
  const shown = shownCalendarItems(grid, look.hidden, draft);

  const lastDay = shiftDayString(range.from, range.days - 1);
  const titleDay =
    look.view === "week" && !(day >= range.from && day <= lastDay)
      ? shiftDayString(range.from, 3)
      : day;
  const sidebarTools = (
    <>
      <IconButton label="Search" onClick={search}>
        <Search />
      </IconButton>
      <IconButton label="New item" onClick={addNew}>
        <SquarePen />
      </IconButton>
    </>
  );
  const sidebarToggle = (
    <IconButton
      label={look.sidebar ? "Hide sidebar" : "Show sidebar"}
      onClick={() => changeLook({ sidebar: !look.sidebar })}
    >
      <PanelLeft />
    </IconButton>
  );

  const itemHeader = fields ? (
    <CalendarItemHeader
      fields={fields}
      record={record}
      onChange={change}
      onToggleComplete={(completed) =>
        record && void toggleSessionComplete(record.id, completed).catch(failed)
      }
      onDuplicate={() => record && duplicate(record)}
      onDelete={() => record && void remove(record)}
    />
  ) : null;
  const itemBody = selectedPageId ? (
    <CalendarAttachedPage
      page={pagesById[selectedPageId] ?? null}
      loading={pageLoading}
      error={pageError}
      spaces={spaceSummaries}
      saving={saving}
      onAddToLibrary={addPageToLibrary}
    />
  ) : task ? (
    <CalendarAssignedTask task={task} />
  ) : fields ? (
    <CalendarItemEditor
      key={record?.id ?? draftId}
      fields={fields}
      record={record}
      saving={saving}
      reminderMinutes={(settings ?? DEFAULT_CALENDAR_SETTINGS).reminder_minutes_before}
      pageTitle={record ? pagesById[record.attached_page_id]?.title : undefined}
      onChange={change}
      onToggleComplete={(completed) =>
        record && void toggleSessionComplete(record.id, completed).catch(failed)
      }
      onOpenPage={() => record && void openAttachedPage(record.attached_page_id)}
      onOpenLink={(url) => void openExternalLink(url).catch(failed)}
      onOpenSettings={() => setSettingsOpen(true)}
      onCancel={close}
      onSave={saveDraft}
    />
  ) : null;
  const openName = selectedPageId ? "Attached page" : task ? "Assigned task" : "Calendar item";
  const openHeader =
    selectedPageId || task ? (
      <Text size="control" weight="medium" className="min-w-0 flex-1 pl-1">
        {openName}
      </Text>
    ) : (
      itemHeader
    );

  const items = {
    timeZone: timezone,
    today,
    weekends: look.weekends,
    selectedId,
    ...shown,
    onOpenEvent: (item: { id: string }) => item.id !== draftId && open(item.id),
    onOpenAllDayEvent: (item: { id: string }) => item.id !== draftId && open(item.id),
    onSelectSession: (item: { id: string }) => item.id !== draftId && open(item.id),
    onOpenDueItem: (item: { id: string }) => item.id !== draftId && open(item.id),
    onOpenDay: (picked: DayString) => go(picked, { view: "day" }),
  };

  return (
    <div
      ref={root}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      className="flex size-full min-h-0 min-w-0 outline-none"
    >
      <FramedPage
        autoSaveId="calendar"
        header={
          <CalendarBar
            look={look}
            day={day}
            today={today}
            start={
              look.sidebar ? undefined : (
                <>
                  {sidebarToggle}
                  {sidebarTools}
                </>
              )
            }
            go={go}
            onLook={changeLook}
            onOpenSettings={() => setSettingsOpen(true)}
          />
        }
        headerLine={false}
        start={{
          id: "calendars",
          label: "Resize the sidebar",
          width: 224,
          minWidth: 208,
          maxWidth: 320,
          collapsed: !look.sidebar,
          headerLine: false,
          header: <FramedBar start={sidebarToggle}>{sidebarTools}</FramedBar>,
          content: (
            <CalendarSidebar
              day={day}
              today={today}
              band={month ? undefined : { from: range.from, to: lastDay }}
              onPick={(picked) => go(picked)}
              hidden={look.hidden}
              onToggle={(id) =>
                changeLook({
                  hidden: isHidden(id)
                    ? look.hidden.filter((other) => other !== id)
                    : [...look.hidden, id],
                })
              }
              onUsableHours={() => setSettingsOpen(true)}
            />
          ),
        }}
        end={
          look.panel
            ? {
                id: "details",
                label: "Resize the details",
                width: 288,
                minWidth: 264,
                maxWidth: 480,
                narrow: somethingOpen ? "cover" : "hide",
                headerLine: false,
                header: (
                  <CalendarDetailsBar
                    open={somethingOpen ? openHeader : undefined}
                    searchBox={searchBox}
                    query={query}
                    onQuery={setQuery}
                    onClose={closeTop}
                    onHide={() => changeLook({ panel: false })}
                  />
                ),
                content:
                  itemBody ??
                  (query.trim() ? (
                    <CalendarSearch
                      query={query}
                      timezone={timezone}
                      onOpen={({ record: found, day: at }) => {
                        go(at);
                        setPressedId("");
                        selectEvent(found.id);
                      }}
                    />
                  ) : (
                    <CalendarOverview
                      shortfalls={shortfallDueItems(grid.dueItems)}
                      suggestions={suggestions}
                      changes={changes}
                      saving={saving}
                      onOpenDue={(item) => {
                        go(item.dueDay);
                        open(item.id);
                      }}
                      onAccept={acceptSuggestion}
                      onDecline={declineSuggestion}
                      onUndo={undoChange}
                    />
                  )),
              }
            : null
        }
      >
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
          <Text as="h1" size="title" weight="semibold" tone="bright" className="m-0 px-3.5 pb-1.5">
            {monthFormat.format(dayDate(titleDay))}
          </Text>
          {error ? (
            <ErrorState
              title="Calendar couldn't load"
              line={error}
              action={{ label: "Try again", onClick: () => void loadWeek() }}
            />
          ) : loading && events.length === 0 && !settings ? (
            <PaneLoading label="Calendar" />
          ) : month ? (
            <CalendarMonthGrid
              {...items}
              month={day}
              onAddOn={(at) => startDraft(at, null, "event")}
            />
          ) : (
            <CalendarWeekGrid
              {...items}
              label={range.days === 1 ? "Private calendar day" : "Private calendar week"}
              weekStart={range.from}
              days={range.days}
              usableHours={grid.usableHours}
              shadeHours={look.shadeHours}
              showShortfalls={false}
              startHour={0}
              endHour={24}
              onToggleSessionComplete={(gridId, completed) => {
                const eventId = grid.eventIdByGridId[gridId];
                if (eventId) void toggleSessionComplete(eventId, completed).catch(failed);
              }}
              onOpenAttachedPage={(page, session) => {
                open(session.id);
                void openAttachedPage(page.id);
              }}
              onAddAt={(at, minute) => startDraft(at, minute)}
              onAddAllDay={(at) => startDraft(at, null, "event")}
            />
          )}
        </div>
      </FramedPage>

      {look.panel || !itemBody ? null : (
        <CalendarItemPopover
          key={selectedPageId ?? selectedId}
          itemId={selectedId}
          root={root}
          label={openName}
          focus={Boolean(draft)}
          header={openHeader}
          onDock={() => changeLook({ panel: true })}
          onClose={closeTop}
        >
          {itemBody}
        </CalendarItemPopover>
      )}

      <CalendarSettingsDialog
        open={settingsOpen}
        settings={settings}
        saving={saving}
        onClose={() => setSettingsOpen(false)}
        onSave={async (input) => {
          await updateSettings(input);
        }}
      />
    </div>
  );
}
