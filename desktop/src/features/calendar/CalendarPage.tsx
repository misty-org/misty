import { useMemo, useRef, useState } from "react";
import {
  FramedPage,
  ShortcutsDialog,
  Text,
  serverNow,
  useNow,
  type CalendarChange,
  type CalendarRange,
  type DayString,
} from "@misty-ui/desktop";
import { wallTimeOf } from "@misty/work/calendar/weekLayout";
import { useUnfocusedKeys } from "@/shared/hooks/useUnfocusedKeys";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspaceTitlePort";
import { useReportPageTravel } from "@/features/app-windows";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { CalendarBar } from "./CalendarBar";
import { CalendarDetails, CalendarOpenPage } from "./CalendarDetails";
import { CalendarDetailsBar } from "./CalendarDetailsBar";
import { CalendarDays } from "./CalendarDays";
import { CalendarItemEditor, CalendarItemHeader } from "./CalendarItemEditor";
import { CalendarItemPopover } from "./CalendarItemPopover";
import { calendarKeys } from "./calendarKeys";
import { colorOfKind, toneOfColor } from "./calendarKinds";
import { calendarShortcuts } from "./calendarShortcuts";
import { draftId, gridIdOf, shownCalendarItems } from "./calendarShownItems";
import type { CalendarPageProps } from "./calendarTasks";
import { CalendarRepeatDialog } from "./CalendarRepeatDialog";
import { isFirstRepeat, repeatDayOf, splitScopesOf } from "./calendarRepeats";
import { CalendarSettingsDialog } from "./CalendarSettingsDialog";
import { failed } from "./CalendarSidePanel";
import { CalendarSlots } from "./CalendarSlots";
import {
  DEFAULT_CALENDAR_SETTINGS,
  buildCalendarGridView,
  shiftDayString,
  taskDueId,
} from "./calendarGridAdapter";
import {
  draftFields,
  drawnFields,
  fieldsOf,
  minutesOf,
  type CalendarItemFields,
} from "./calendarItemFields";
import { useCalendarStore } from "./calendarStore";
import { calendarTitles, useCalendarLook, type CalendarLook } from "./calendarView";
import { useCalendarChanges } from "./useCalendarChanges";
import { useCalendarDays } from "./useCalendarDays";
import { newId, useCalendarDraft } from "./useCalendarDraft";
import { hasCopied, useCalendarPicked } from "./useCalendarPicked";
import { useTaskDrag } from "./useTaskDrag";

/** The person's own days, with their tasks on them. */
export function CalendarPage({
  toolbar,
  toolbarLine,
  sidebarHeaderSlot,
  sidebarSlot,
  onShowSidebar,
  onToggleSidebar,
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

  const setDay = useCalendarStore((state) => state.setDay);
  const updateSettings = useCalendarStore((state) => state.updateSettings);
  const openAttachedPage = useCalendarStore((state) => state.openAttachedPage);
  const closeAttachedPage = useCalendarStore((state) => state.closeAttachedPage);
  const selectEvent = useCalendarStore((state) => state.selectEvent);

  const [look, changeLook] = useCalendarLook();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [picksDate, setPicksDate] = useState(false);
  // The occurrence pressed on the calendar, apart from the item it belongs to.
  const [pressedId, setPressedId] = useState("");
  const [query, setQuery] = useState("");
  const root = useRef<HTMLDivElement>(null);
  const days = useRef<HTMLDivElement>(null);
  const searchBox = useRef<HTMLInputElement>(null);

  const now = useNow();
  const timezone = settings?.timezone || DEFAULT_CALENDAR_SETTINGS.timezone;
  const today = wallTimeOf(new Date(now).toISOString(), timezone).day as DayString;
  const writing = useCalendarDraft(timezone);
  const { draft, setDraft, madeId, leaveDraft } = writing;
  const { day, range } = useCalendarDays(look, today);
  useReportPageTravel({
    canBack: useCalendarStore((state) => state.at > 0),
    canForward: useCalendarStore((state) => state.at < state.visited.length - 1),
    go: useCalendarStore((state) => state.travel),
  });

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
    // The times in it are written as the clock is set.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [range.from, range.days, events, settings, shortfalls, tasks, pagesById, look.clock],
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
    if (next !== day) setDay(next);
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
  const openFound = (eventId: string) => {
    setPressedId("");
    selectEvent(eventId);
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
    const at = visible && look.view !== "month" ? today : day;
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
      requestAnimationFrame(() => requestAnimationFrame(() => searchBox.current?.focus()));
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

  const picked = useCalendarPicked({
    timezone,
    grid,
    openId: record ? selectedId : "",
    remove,
    close,
    onDone,
  });
  const { inHand } = picked;
  const { placing, drag: dragTask } = useTaskDrag({
    root: days,
    timezone,
    tone: toneOfColor(colorOfKind("sessions", look.colors)),
    onPlaceTask,
    onDone,
  });

  const letGo = picked.ids.length ? () => picked.setChosen([]) : undefined;
  const onKey = calendarKeys({
    go,
    look,
    day,
    today,
    onLook: changeLook,
    onNew: addNew,
    onSearch: search,
    onGoToDate: () => setPicksDate(true),
    onToggleSidebar,
    onShortcuts: () => setShortcutsOpen(true),
    onClose: letGo ?? (openTaskId ? () => onOpenTask(null) : somethingOpen ? closeTop : undefined),
    items: {
      paste: hasCopied() ? () => picked.paste({ day, minute: null }) : undefined,
      ...(inHand.length
        ? {
            copy: () => picked.copy(),
            cut: () => picked.cut(),
            duplicate: () => picked.duplicate(),
            remove: () => picked.removeAll(),
          }
        : {}),
    },
  });

  useUnfocusedKeys(root, onKey);

  const shown = useMemo(
    () =>
      shownCalendarItems(grid, { hidden: look.hidden, colors: look.colors }, draft?.fields ?? null),
    [grid, look.hidden, look.colors, draft?.fields],
  );
  const linkedTask = record?.linked_task_id
    ? tasks.find((task) => task.id === record.linked_task_id)
    : undefined;
  const isNew = Boolean(draft) || (record !== null && record.id === madeId);

  const lastDay = shiftDayString(range.from, range.days - 1);
  const { title, week, tabTitle } = calendarTitles(look, day, range);
  useWorkspaceViewTitleSafe(undefined, tabTitle);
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
      timezone={timezone}
      colors={look.colors}
      reminderMinutes={(settings ?? DEFAULT_CALENDAR_SETTINGS).reminder_minutes_before}
      pageTitle={record ? pagesById[record.attached_page_id]?.title : undefined}
      task={linkedTask && `${linkedTask.key} ${linkedTask.title}`}
      onOpenTask={() => linkedTask && openTask(linkedTask.id)}
      onChange={change}
      splits={record && openRepeat ? splitScopesOf(record, openRepeat, timezone) : []}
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

  const press = (item: { id: string }) => item.id !== draftId && open(item.id);
  const items = {
    timeZone: timezone,
    today,
    weekends: look.weekends,
    selectedId,
    pickedIds: picked.ids,
    placing,
    ...shown,
    onOpenEvent: press,
    onOpenAllDayEvent: press,
    onSelectSession: press,
    onOpenDueItem: press,
    onOpenDay: (picked: DayString) => go(picked, { view: "day" }),
    onAdd: (drawn: CalendarRange) => startDraft(drawnFields(drawn)),
    onPressEmpty: () => {
      letGo?.();
      onOpenTask(null);
      if (somethingOpen) close();
    },
    onReschedule: (moved: CalendarChange) => picked.moveTogether(moved) || reschedule(moved),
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
            title={title}
            week={week}
            picksDate={picksDate}
            onPicksDate={setPicksDate}
            go={go}
            onLook={changeLook}
            onNew={addNew}
            onSearch={sidebarHeaderSlot ? undefined : search}
            onOpenSettings={() => setSettingsOpen(true)}
            onShortcuts={() => setShortcutsOpen(true)}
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
                    onOpenFound={openFound}
                  />
                ),
              }
            : null)
        }
      >
        <CalendarDays
          area={days}
          picked={picked}
          timezone={timezone}
          items={items}
          look={look}
          day={day}
          range={range}
          grid={grid}
          onLook={changeLook}
          onOpen={open}
          onGo={go}
          onComplete={complete}
          onLetGo={letGo}
          onOpenTask={openTask}
          onNew={(place) => startDraft(draftFields(place.day, place.minute))}
          onShortcuts={() => setShortcutsOpen(true)}
        />
      </FramedPage>
      <CalendarSlots
        header={sidebarHeaderSlot}
        body={sidebarSlot}
        searchBox={searchBox}
        query={query}
        onQuery={setQuery}
        timezone={timezone}
        tasks={tasks}
        day={day}
        today={today}
        band={look.view === "month" ? undefined : { from: range.from, to: lastDay }}
        look={look}
        onLook={changeLook}
        go={go}
        openTaskId={openTaskId}
        onOpenTask={openTask}
        onOpenFound={openFound}
        onUsableHours={() => setSettingsOpen(true)}
        onPlanTask={onPlanTask}
        onDragTask={dragTask}
      />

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
        look={look}
        onLook={changeLook}
        onClose={() => setSettingsOpen(false)}
        onSave={updateSettings}
      />
      {shortcutsOpen ? (
        <ShortcutsDialog groups={calendarShortcuts} onClose={() => setShortcutsOpen(false)} />
      ) : null}
    </div>
  );
}
