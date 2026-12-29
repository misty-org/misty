import { useMemo, useRef, useState } from "react";
import {
  CalendarMonthGrid,
  CalendarWeekGrid,
  ErrorState,
  FramedPage,
  Portal,
  PaneLoading,
  SearchField,
  Text,
  dayDate,
  parseDateQuery,
  serverNow,
  useNow,
  type CalendarRange,
  type DayString,
} from "@misty/ui";
import { wallTimeOf } from "@misty/work/calendar/week_layout";
import { useUnfocusedKeys } from "@/shared/hooks/use_unfocused_keys";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { CalendarBar } from "./CalendarBar";
import { CalendarDetails, CalendarOpenPage } from "./CalendarDetails";
import { CalendarDetailsBar } from "./CalendarDetailsBar";
import { CalendarItemEditor, CalendarItemHeader } from "./CalendarItemEditor";
import { CalendarItemPopover } from "./CalendarItemPopover";
import { calendarKeys } from "./calendar_keys";
import { draftId, gridIdOf, shownCalendarItems } from "./calendar_shown_items";
import type { CalendarPageProps, CalendarTask } from "./calendar_tasks";
import { CalendarRepeatDialog } from "./CalendarRepeatDialog";
import { isFirstRepeat, repeatDayOf } from "./calendar_repeats";
import { CalendarSearch } from "./CalendarSearch";
import { CalendarSettingsDialog } from "./CalendarSettingsDialog";
import { failed } from "./CalendarSidePanel";
import { CalendarSidebar } from "./CalendarSidebar";
import {
  DEFAULT_CALENDAR_SETTINGS,
  buildCalendarGridView,
  shiftDayString,
  taskDueId,
} from "./calendar_grid_adapter";
import {
  draftFields,
  drawnFields,
  fieldsOf,
  minutesOf,
  type CalendarItemFields,
} from "./calendar_item_fields";
import { useCalendarStore } from "./calendar_store";
import { stepFrom, useCalendarLook, type CalendarLook } from "./calendar_view";
import { useCalendarChanges } from "./use_calendar_changes";
import { useCalendarDays } from "./use_calendar_days";
import { newId, useCalendarDraft } from "./use_calendar_draft";

const monthFormat = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });

const noTasks: readonly CalendarTask[] = [];

/** The Tasks page laid out as a calendar: the owner's private days, with the page's tasks on them. */
export function CalendarPage({
  toolbar,
  toolbarLine,
  sidebarHeaderSlot,
  sidebarSlot,
  onShowSidebar,
  end,
  tasks,
  spaces,
  openTaskId,
  onOpenTask,
  onPlaceTask,
  onPlanTask,
  onDone,
}: CalendarPageProps) {
  const settings = useCalendarStore((state) => state.settings);
  const events = useCalendarStore((state) => state.events);
  const shortfalls = useCalendarStore((state) => state.shortfalls);
  const pagesById = useCalendarStore((state) => state.pagesById);
  const selectedEventId = useCalendarStore((state) => state.selectedEventId);
  const selectedPageId = useCalendarStore((state) => state.selectedPageId);
  const loading = useCalendarStore((state) => state.loading);
  const error = useCalendarStore((state) => state.error);

  const setDay = useCalendarStore((state) => state.setDay);
  const loadWeek = useCalendarStore((state) => state.loadWeek);
  const updateSettings = useCalendarStore((state) => state.updateSettings);
  const openAttachedPage = useCalendarStore((state) => state.openAttachedPage);
  const closeAttachedPage = useCalendarStore((state) => state.closeAttachedPage);
  const selectEvent = useCalendarStore((state) => state.selectEvent);

  const [look, changeLook] = useCalendarLook();
  const [settingsOpen, setSettingsOpen] = useState(false);
  // The occurrence pressed on the calendar, apart from the item it belongs to.
  const [pressedId, setPressedId] = useState("");
  const [query, setQuery] = useState("");
  const root = useRef<HTMLDivElement>(null);
  const searchBox = useRef<HTMLInputElement>(null);

  const now = useNow();
  const timezone = settings?.timezone || DEFAULT_CALENDAR_SETTINGS.timezone;
  const today = wallTimeOf(new Date(now).toISOString(), timezone).day as DayString;
  const writing = useCalendarDraft(timezone);
  const { draft, setDraft, madeId, leaveDraft } = writing;
  const { day, range } = useCalendarDays(look, today);
  const month = look.view === "month";

  const grid = useMemo(
    () =>
      buildCalendarGridView({
        weekStart: range.from,
        days: range.days,
        events,
        settings,
        shortfalls,
        tasks,
        pagesById,
      }),
    [range.from, range.days, events, settings, shortfalls, tasks, pagesById],
  );

  const record =
    !draft && selectedEventId ? (events.find((item) => item.id === selectedEventId) ?? null) : null;
  const fields = draft?.fields ?? (record ? fieldsOf(record, timezone) : null);
  const somethingOpen = Boolean(fields || selectedPageId);
  const selectedId = draft
    ? draftId
    : openTaskId
      ? taskDueId(openTaskId)
      : record
        ? gridIdOf(grid, record.id, pressedId)
        : "";
  const openRepeat = record ? repeatDayOf(record, selectedId, timezone) : null;

  const close = () => {
    leaveDraft();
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
  const openTask = (taskId: string) => {
    leaveDraft();
    setPressedId("");
    selectEvent(null);
    closeAttachedPage();
    onOpenTask(taskId);
  };
  const open = (gridId: string) => {
    const task = grid.taskByDueId[gridId];
    if (task) {
      openTask(task.id);
      return;
    }
    leaveDraft();
    onOpenTask(null);
    setPressedId(gridId);
    closeAttachedPage();
    selectEvent(grid.eventIdByGridId[gridId] ?? gridId);
  };
  const startDraft = (fields: CalendarItemFields) => {
    leaveDraft();
    onOpenTask(null);
    setPressedId("");
    selectEvent(null);
    closeAttachedPage();
    setDraft({ id: newId(), fields });
  };
  const addNew = () => {
    const visible = today >= range.from && today < shiftDayString(range.from, range.days);
    const at = visible && !month ? today : day;
    const nowMinutes = minutesOf(wallTimeOf(new Date(serverNow()).toISOString(), timezone).clock);
    const minute = at === today ? Math.min(Math.ceil(nowMinutes / 30) * 30, 23 * 60) : 10 * 60;
    startDraft(draftFields(at, minute));
  };
  const search = () => {
    if (sidebarHeaderSlot) {
      requestAnimationFrame(() => searchBox.current?.focus());
      return;
    }
    if (onShowSidebar) {
      onShowSidebar();
      requestAnimationFrame(() =>
        requestAnimationFrame(() => searchBox.current?.focus()),
      );
      return;
    }
    changeLook({ panel: true });
    end?.onClose?.();
    close();
    requestAnimationFrame(() => searchBox.current?.focus());
  };

  const { change, duplicate, split, remove, complete, reschedule, hold, asked, setAsked } =
    useCalendarChanges({
      timezone,
      grid,
      record,
      writing,
      setPressedId,
      close,
      onPlaceTask,
      onDone,
    });

  const onKey = calendarKeys({
    go,
    look,
    day,
    today,
    onNew: addNew,
    onSearch: search,
    onClose: openTaskId ? () => onOpenTask(null) : somethingOpen ? closeTop : undefined,
  });

  useUnfocusedKeys(root, onKey);

  const isHidden = (id: CalendarLook["hidden"][number]) => look.hidden.includes(id);
  const shown = shownCalendarItems(grid, look.hidden, draft?.fields ?? null);
  const planned = new Set(events.map((item) => item.linked_task_id));
  const toPlan = isHidden("tasks")
    ? noTasks
    : tasks.filter((task) => task.mine && !task.due && !planned.has(task.id));
  const linkedTask = record?.linked_task_id
    ? tasks.find((task) => task.id === record.linked_task_id)
    : undefined;
  const isNew = Boolean(draft) || (record !== null && record.id === madeId);

  const lastDay = shiftDayString(range.from, range.days - 1);
  const titleDay =
    look.view === "week" && !(day >= range.from && day <= lastDay)
      ? shiftDayString(range.from, 3)
      : day;
  const itemHeader = fields ? (
    <CalendarItemHeader
      fields={fields}
      record={record}
      isNew={isNew}
      onChange={change}
      onToggleComplete={(completed) => record && complete(record, completed, openRepeat)}
      onDuplicate={() => record && duplicate(record)}
      onDelete={() => record && remove(record, openRepeat)}
    />
  ) : null;
  const itemBody = selectedPageId ? (
    <CalendarOpenPage pageId={selectedPageId} spaces={spaces} />
  ) : fields ? (
    <CalendarItemEditor
      key={draft?.id ?? record?.id}
      fields={fields}
      record={record}
      isNew={isNew}
      reminderMinutes={(settings ?? DEFAULT_CALENDAR_SETTINGS).reminder_minutes_before}
      pageTitle={record ? pagesById[record.attached_page_id]?.title : undefined}
      task={linkedTask && `${linkedTask.key} ${linkedTask.title}`}
      onOpenTask={() => linkedTask && openTask(linkedTask.id)}
      onChange={change}
      splits={
        !record || !openRepeat
          ? []
          : isFirstRepeat(record, openRepeat, timezone)
            ? ["one"]
            : ["one", "following"]
      }
      onSplit={(scope) =>
        record &&
        openRepeat &&
        split(
          record,
          openRepeat,
          scope,
          scope === "one"
            ? `This ${record.title} no longer repeats`
            : `${record.title} changes from here on`,
        )
      }
      onToggleComplete={(completed) => record && complete(record, completed, openRepeat)}
      onOpenPage={() => record && void openAttachedPage(record.attached_page_id)}
      onOpenLink={(url) => void openExternalLink(url).catch(failed)}
      onOpenSettings={() => setSettingsOpen(true)}
      onDone={close}
    />
  ) : null;
  const openName = selectedPageId ? "Attached page" : "Calendar item";
  const openHeader = selectedPageId ? (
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
    onAdd: (drawn: CalendarRange) => startDraft(drawnFields(drawn)),
    onPressEmpty: () => {
      onOpenTask(null);
      if (somethingOpen) close();
    },
    onReschedule: reschedule,
    onHold: hold,
  };

  return (
    <div
      ref={root}
      tabIndex={-1}
      onKeyDown={(event) => {
        // An open menu or dialog has keys of its own, and React passes them up to here.
        if (event.currentTarget.contains(event.target as Node)) onKey(event);
      }}
      className="flex size-full min-h-0 min-w-0 outline-none"
    >
      <FramedPage
        autoSaveId="calendar"
        toolbar={toolbar}
        toolbarLine={toolbarLine}
        header={
          <CalendarBar
            look={look}
            day={day}
            today={today}
            title={monthFormat.format(dayDate(titleDay))}
            go={go}
            onLook={changeLook}
            onNew={addNew}
            onSearch={sidebarHeaderSlot ? undefined : search}
            onOpenSettings={() => setSettingsOpen(true)}
          />
        }
        end={
          end ??
          (look.panel
            ? {
                id: "details",
                label: "Resize the details",
                width: 288,
                minWidth: 264,
                maxWidth: 480,
                narrow: somethingOpen ? "cover" : "hide",
                header: (
                  <CalendarDetailsBar
                    open={somethingOpen ? openHeader : undefined}
                    showSearch={!sidebarHeaderSlot}
                    searchBox={searchBox}
                    query={query}
                    onQuery={setQuery}
                    onClose={closeTop}
                    onHide={() => changeLook({ panel: false })}
                  />
                ),
                content: itemBody ?? (
                  <CalendarDetails
                    query={sidebarHeaderSlot ? "" : query}
                    timezone={timezone}
                    tasks={tasks}
                    dueItems={grid.dueItems}
                    go={go}
                    onOpenTask={openTask}
                    onOpen={open}
                    onOpenFound={(id) => {
                      setPressedId("");
                      selectEvent(id);
                    }}
                  />
                ),
              }
            : null)
        }
      >
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
          {error ? (
            <ErrorState
              title="Calendar couldn't load"
              line={error}
              action={{ label: "Try again", onClick: () => void loadWeek() }}
            />
          ) : loading && events.length === 0 && !settings ? (
            <PaneLoading label="Calendar" />
          ) : month ? (
            <CalendarMonthGrid {...items} month={day} />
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
                const item = events.find((other) => other.id === grid.eventIdByGridId[gridId]);
                if (item) complete(item, completed, repeatDayOf(item, gridId, timezone));
              }}
              onOpenAttachedPage={(page, session) => {
                open(session.id);
                void openAttachedPage(page.id);
              }}
              onTurn={(direction) => go(stepFrom(look, day, direction))}
            />
          )}
        </div>
      </FramedPage>
      {sidebarHeaderSlot ? (
        <Portal container={sidebarHeaderSlot}>
          <SearchField
            ref={searchBox}
            wide
            aria-label="Search the calendar"
            placeholder="Search or jump to date"
            containerClassName="flex-1"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
            onKeyDown={(event) => {
              if (event.key !== "Enter") return;
              const jumped = parseDateQuery(query, { now: new Date(serverNow()) });
              if (!jumped) return;
              event.preventDefault();
              go(jumped);
              setQuery("");
            }}
          />
        </Portal>
      ) : null}
      {sidebarSlot ? (
        <Portal container={sidebarSlot}>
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
            toPlan={toPlan}
            openTaskId={openTaskId}
            onOpenTask={openTask}
            onPlanTask={onPlanTask}
            search={
              query.trim() ? (
                <CalendarSearch
                  query={query}
                  timezone={timezone}
                  tasks={tasks}
                  onJump={(jumped) => {
                    go(jumped);
                    setQuery("");
                  }}
                  onOpenTask={(task) => {
                    if (task.due) go(task.due);
                    openTask(task.id);
                    setQuery("");
                  }}
                  onOpen={({ record, day: foundDay }) => {
                    go(foundDay);
                    setPressedId("");
                    selectEvent(record.id);
                    setQuery("");
                  }}
                />
              ) : undefined
            }
          />
        </Portal>
      ) : null}

      {(look.panel && !end) || openTaskId || !itemBody ? null : (
        <CalendarItemPopover
          key={selectedPageId ?? draft?.id ?? record?.id ?? selectedId}
          itemId={selectedId}
          place={fields ? [fields.allDay, fields.day, fields.lastDay, fields.start].join() : ""}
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

      {asked ? (
        <CalendarRepeatDialog
          title={asked.item.title}
          verb={asked.verb}
          first={isFirstRepeat(asked.item, asked.day, timezone)}
          onPick={asked.onPick}
          onClose={() => setAsked(null)}
        />
      ) : null}

      <CalendarSettingsDialog
        open={settingsOpen}
        settings={settings}
        onClose={() => setSettingsOpen(false)}
        onSave={updateSettings}
      />
    </div>
  );
}
