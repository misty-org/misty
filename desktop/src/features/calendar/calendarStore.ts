import { createStore, useStore, type StoreApi } from "zustand";
import { serverNow, syncServerClock, type DayString } from "@misty-ui/desktop";
import {
  REMIND_AS_SET,
  type CalendarChangeRecord,
  type CalendarEventRecord,
  type CalendarRecurrence,
  type CalendarSettingsRecord,
  type CalendarShortfall,
} from "@misty/work/calendar/calendarTypes";
import type { OwnerPageRecord } from "@misty/work/pages/pageTypes";
import {
  calendarAPI,
  ownerPagesAPI,
  type AddPageToLibraryResult,
  type CreateCalendarEventInput,
  type UpdateCalendarEventInput,
  type UpdateCalendarSettingsInput,
} from "./api/calendarApi";
import { startOfWeekDayString, weekRangeIso } from "./calendarGridAdapter";
import { allLayoutViews, useWorkspaceStore, useWorkspaceViewId } from "@/features/app-windows";
import { errorText } from "@/shared/lib/format";
import type { CalendarLook } from "./calendarView";

interface CalendarStoreState {
  /** The first day of the range that is loaded and drawn. */
  weekStart: DayString;
  /** How many days the range covers. */
  days: number;
  /** The day the calendar is on, once it has been moved. */
  day: DayString | null;
  /** How many days it draws, once its tab has shown it. */
  shape: Pick<CalendarLook, "view" | "count"> | null;
  /** The days it was on, for back and forward. `null` is the day it opened on. */
  visited: (DayString | null)[];
  /** Where in `visited` it is. */
  at: number;
  settings: CalendarSettingsRecord | null;
  events: CalendarEventRecord[];
  suggestions: CalendarChangeRecord[];
  changes: CalendarChangeRecord[];
  shortfalls: CalendarShortfall[];
  pagesById: Record<string, OwnerPageRecord>;
  selectedEventId: string | null;
  selectedPageId: string | null;
  pageLoading: boolean;
  pageError: string;
  loading: boolean;
  saving: boolean;
  error: string;
  setDay: (day: DayString) => void;
  setShape: (shape: Pick<CalendarLook, "view" | "count">) => void;
  /** Goes back or forward through the days it was on. */
  travel: (delta: -1 | 1) => void;
  setRange: (from: DayString, days: number) => void;
  /** Loads the range. */
  loadWeek: () => Promise<void>;
  updateSettings: (input: UpdateCalendarSettingsInput) => Promise<CalendarSettingsRecord>;
  /** Shows a new item at once and saves it. */
  createEvent: (input: CreateCalendarEventInput & { id: string }) => Promise<void>;
  /**
   * Shows a change at once and saves it, one after another, each on the revision before it.
   * `known` is the item as it was last seen, for one that isn't in the range that is loaded.
   */
  patchEvent: (
    eventId: string,
    input: Omit<UpdateCalendarEventInput, "revision">,
    known?: CalendarEventRecord,
  ) => Promise<void>;
  /**
   * Takes repeats out of `item`, which goes on with the rule that is left, and makes them an item
   * of their own. Either both are saved or neither is.
   */
  splitEvent: (
    item: CalendarEventRecord,
    left: CalendarRecurrence,
    own: CreateCalendarEventInput & { id: string },
  ) => Promise<void>;
  toggleSessionComplete: (eventId: string, completed: boolean) => Promise<void>;
  trashEvent: (eventId: string) => Promise<void>;
  restoreEvent: (eventId: string) => Promise<void>;
  acceptSuggestion: (changeId: string) => Promise<void>;
  declineSuggestion: (changeId: string) => Promise<void>;
  undoChange: (changeId: string) => Promise<void>;
  openAttachedPage: (pageId: string) => Promise<void>;
  closeAttachedPage: () => void;
  addPageToLibrary: (
    pageId: string,
    spaceId: string,
    name?: string,
  ) => Promise<AddPageToLibraryResult>;
  selectEvent: (eventId: string | null) => void;
  reset: () => void;
}

function upsertEvent(
  events: readonly CalendarEventRecord[],
  updated: CalendarEventRecord,
): CalendarEventRecord[] {
  const exists = events.some((item) => item.id === updated.id);
  return exists
    ? events.map((item) => (item.id === updated.id ? updated : item))
    : [...events, updated];
}

/** How many days back and forward remember. */
const KEPT_DAYS = 100;

let writes: Promise<unknown> = Promise.resolve();
let initializedDefaultTz = false;

function localTimezone(): string | null {
  try {
    const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
    return tz && tz !== "UTC" && tz !== "Etc/UTC" ? tz : null;
  } catch {
    return null;
  }
}

function isUnsavedDefaultTimezone(settings: CalendarSettingsRecord): boolean {
  const unsetTime = !settings.updated_at || settings.updated_at.startsWith("0001-");
  return unsetTime && settings.timezone === "UTC";
}

/** A change that is on screen and still on its way to the server. */
type Edit = {
  id: string;
  apply: (item: CalendarEventRecord | undefined) => CalendarEventRecord | undefined;
};
let edits: Edit[] = [];
/** The last revision the server gave each item changed here, for one that has left the range. */
const revisions = new Map<string, number>();

/** What the server sent, under the changes it hasn't had yet. */
function withEdits(events: readonly CalendarEventRecord[]): CalendarEventRecord[] {
  return edits.reduce<CalendarEventRecord[]>(
    (shown, edit) => {
      const changed = edit.apply(shown.find((item) => item.id === edit.id));
      return changed ? upsertEvent(shown, changed) : shown.filter((item) => item.id !== edit.id);
    },
    [...events],
  );
}

/** Saves after everything before it has been saved. */
function inTurn<Result>(save: () => Promise<Result>): Promise<Result> {
  const write = writes.then(save);
  writes = write.catch(() => undefined);
  return write;
}

/** A new item as it will be, before the server has made it. */
function newRecord({
  id,
  ...input
}: CreateCalendarEventInput & { id: string }): CalendarEventRecord {
  const now = new Date(serverNow()).toISOString();
  return {
    start_at: null,
    end_at: null,
    due_at: null,
    all_day: false,
    recurrence: {},
    link: "",
    source_site: "",
    source_id: "",
    linked_due_id: "",
    linked_task_id: "",
    attached_page_id: "",
    estimated_minutes: 0,
    location: "",
    color: 0,
    reminder_minutes: REMIND_AS_SET,
    note: "",
    ...input,
    id,
    done_at: null,
    moved_note: "",
    unscheduled_reason: "",
    created_by_kind: "owner",
    created_by_bot_id: "",
    owner_touched_at: now,
    last_changed_by: "owner",
    reminder_sent_at: null,
    revision: 0,
    trashed_at: null,
    created_at: now,
    updated_at: now,
  };
}

/** One calendar for each tab, on days of its own. A change to an item shows in all of them. */
const main = makeCalendar();
const byTab = new Map<string, StoreApi<CalendarStoreState>>();

function calendarOf(tabId: string | null): StoreApi<CalendarStoreState> {
  if (!tabId) return main;
  const known = byTab.get(tabId);
  if (known) return known;
  const open = new Set(allLayoutViews(useWorkspaceStore.getState().layout).map((view) => view.id));
  for (const id of byTab.keys()) if (!open.has(id)) byTab.delete(id);
  const made = makeCalendar();
  byTab.set(tabId, made);
  return made;
}

const calendars = () => [main, ...byTab.values()];

function changeEvents(change: (events: CalendarEventRecord[]) => CalendarEventRecord[]) {
  for (const calendar of calendars())
    calendar.setState((state) => ({ events: change(state.events) }));
}

/** A calendar that hasn't been shown yet reads the settings itself. */
function changeSettings(settings: CalendarSettingsRecord) {
  for (const calendar of calendars())
    if (calendar.getState().settings) calendar.setState({ settings });
}

/** Reads what the server has again, in every calendar that has been shown. */
async function reloadAll(): Promise<void> {
  await Promise.all(
    calendars()
      .filter((calendar) => calendar.getState().settings)
      .map((calendar) => calendar.getState().loadWeek()),
  );
}

function useCalendar<Value>(select: (state: CalendarStoreState) => Value): Value {
  return useStore(calendarOf(useWorkspaceViewId()), select);
}

/** The calendar of the tab this is in. Outside a component, the one no tab owns. */
export const useCalendarStore = Object.assign(useCalendar, { getState: main.getState });

function makeCalendar(): StoreApi<CalendarStoreState> {
  let loads = 0;
  return createStore<CalendarStoreState>((set, get) => ({
    weekStart: startOfWeekDayString(),
    days: 7,
    day: null,
    shape: null,
    visited: [null],
    at: 0,
    settings: null,
    events: [],
    suggestions: [],
    changes: [],
    shortfalls: [],
    pagesById: {},
    selectedEventId: null,
    selectedPageId: null,
    pageLoading: false,
    pageError: "",
    loading: false,
    saving: false,
    error: "",

    setDay: (day) =>
      set((now) => {
        if (now.day === day) return now;
        const visited = [...now.visited.slice(0, now.at + 1), day].slice(-KEPT_DAYS);
        return { day, visited, at: visited.length - 1 };
      }),
    travel: (delta) =>
      set((now) => {
        const at = now.at + delta;
        if (at < 0 || at >= now.visited.length) return now;
        return { at, day: now.visited[at] ?? null };
      }),
    setShape: (shape) => set({ shape }),
    setRange: (weekStart, days) => set({ weekStart, days }),

    loadWeek: async () => {
      loads += 1;
      const load = loads;
      set({ loading: true, error: "" });
      const { from, to } = weekRangeIso(get().weekStart, get().days);
      const startedAt = Date.now();
      try {
        const [range, changes, pages] = await Promise.all([
          calendarAPI.readRange({ from, to, includeSuggestions: true }),
          calendarAPI.listChanges({ limit: 30 }).catch(() => [] as CalendarChangeRecord[]),
          ownerPagesAPI.list({ limit: 100 }).catch(() => [] as OwnerPageRecord[]),
        ]);
        if (range.server_time) {
          const parsed = Date.parse(range.server_time);
          if (Number.isFinite(parsed)) syncServerClock(parsed, Date.now() - startedAt);
        }
        // Moving on quickly leaves earlier weeks still loading; only the last one asked for counts.
        if (load !== loads) return;
        const pagesById: Record<string, OwnerPageRecord> = { ...get().pagesById };
        for (const page of pages) pagesById[page.id] = page;
        let settings = range.settings;
        const detectedTz =
          !initializedDefaultTz && isUnsavedDefaultTimezone(settings) ? localTimezone() : null;
        if (detectedTz) {
          initializedDefaultTz = true;
          settings = { ...settings, timezone: detectedTz };
          void calendarAPI
            .updateSettings({
              timezone: detectedTz,
              usable_hours: settings.usable_hours,
              max_session_minutes: settings.max_session_minutes,
              reminder_minutes_before: settings.reminder_minutes_before,
            })
            .then(changeSettings)
            .catch(() => undefined);
        }
        set({
          settings,
          events: withEdits(range.events ?? []),
          suggestions: (range.suggestions ?? []).filter((item) => item.state === "suggested"),
          shortfalls: range.shortfalls ?? [],
          changes,
          pagesById,
          loading: false,
        });
      } catch (reason) {
        if (load === loads) set({ loading: false, error: errorText(reason) });
      }
    },

    updateSettings: async (input) => {
      set({ saving: true });
      try {
        const updated = await calendarAPI.updateSettings(input);
        set({ settings: updated });
        changeSettings(updated);
        return updated;
      } finally {
        set({ saving: false });
      }
    },

    createEvent: async (input) => {
      const record = newRecord(input);
      const edit: Edit = { id: input.id, apply: (item) => item ?? record };
      edits.push(edit);
      changeEvents(withEdits);
      try {
        const created = await inTurn(() => calendarAPI.createEvent(input));
        edits = edits.filter((item) => item !== edit);
        revisions.set(created.id, created.revision);
        changeEvents((events) => withEdits(upsertEvent(events, created)));
      } catch (reason) {
        edits = edits.filter((item) => item !== edit);
        changeEvents((events) => events.filter((item) => item.id !== input.id));
        throw reason;
      }
    },

    patchEvent: (eventId, input, known) => {
      const { done, ...fields } = input;
      const doneAt = done ? new Date(serverNow()).toISOString() : null;
      const edit: Edit = {
        id: eventId,
        apply: (item = known) =>
          item && { ...item, ...fields, ...(done === undefined ? {} : { done_at: doneAt }) },
      };
      edits.push(edit);
      changeEvents(withEdits);
      return inTurn(async () => {
        const existing = get().events.find((item) => item.id === eventId) ?? known;
        // It was deleted, or never made, while this waited.
        if (!existing) {
          edits = edits.filter((item) => item !== edit);
          return;
        }
        try {
          const updated = await calendarAPI.updateEvent(eventId, {
            ...input,
            revision: Math.max(existing.revision, revisions.get(eventId) ?? 0),
          });
          edits = edits.filter((item) => item !== edit);
          revisions.set(eventId, updated.revision);
          changeEvents((events) => withEdits(upsertEvent(events, updated)));
        } catch (reason) {
          // What is on screen was never saved, so show what the server has.
          edits = edits.filter((item) => item !== edit);
          await reloadAll();
          throw reason;
        }
      });
    },

    splitEvent: async (item, left, own) => {
      const record = newRecord(own);
      const mine: Edit[] = [
        { id: own.id, apply: (made) => made ?? record },
        { id: item.id, apply: (rest = item) => ({ ...rest, recurrence: left }) },
      ];
      const settle = () => {
        edits = edits.filter((edit) => !mine.includes(edit));
      };
      edits.push(...mine);
      changeEvents(withEdits);
      await inTurn(async () => {
        let made = false;
        try {
          const created = await calendarAPI.createEvent(own);
          made = true;
          const existing = get().events.find((other) => other.id === item.id) ?? item;
          const rest = await calendarAPI.updateEvent(item.id, {
            recurrence: left,
            revision: Math.max(existing.revision, revisions.get(item.id) ?? 0),
          });
          settle();
          revisions.set(created.id, created.revision);
          revisions.set(rest.id, rest.revision);
          changeEvents((events) => withEdits(upsertEvent(upsertEvent(events, created), rest)));
        } catch (reason) {
          // The repeats are still in the item, so they can't stand beside it too.
          if (made) await calendarAPI.trashEvent(own.id).catch(() => undefined);
          settle();
          changeEvents((events) => events.filter((other) => other.id !== own.id));
          await reloadAll();
          throw reason;
        }
      });
    },

    toggleSessionComplete: (eventId, completed) => get().patchEvent(eventId, { done: completed }),

    trashEvent: async (eventId) => {
      const edit: Edit = { id: eventId, apply: () => undefined };
      edits.push(edit);
      changeEvents(withEdits);
      for (const calendar of calendars())
        if (calendar.getState().selectedEventId === eventId)
          calendar.setState({ selectedEventId: null });
      try {
        await inTurn(() => calendarAPI.trashEvent(eventId));
        edits = edits.filter((item) => item !== edit);
      } catch (reason) {
        edits = edits.filter((item) => item !== edit);
        await reloadAll();
        throw reason;
      }
    },

    restoreEvent: async (eventId) => {
      const restored = await inTurn(() => calendarAPI.restoreEvent(eventId));
      changeEvents((events) => withEdits(upsertEvent(events, restored)));
    },

    acceptSuggestion: async (changeId) => {
      set({ saving: true });
      try {
        await calendarAPI.acceptSuggestion(changeId);
        await reloadAll();
      } finally {
        set({ saving: false });
      }
    },

    declineSuggestion: async (changeId) => {
      set({ saving: true });
      try {
        const declined = await calendarAPI.declineSuggestion(changeId);
        set((state) => ({
          suggestions: state.suggestions.filter((item) => item.id !== changeId),
          changes: state.changes.map((item) => (item.id === changeId ? declined : item)),
        }));
      } finally {
        set({ saving: false });
      }
    },

    undoChange: async (changeId) => {
      set({ saving: true });
      try {
        await calendarAPI.undoChange(changeId);
        await reloadAll();
      } finally {
        set({ saving: false });
      }
    },

    openAttachedPage: async (pageId) => {
      set({ selectedPageId: pageId, pageLoading: true, pageError: "" });
      try {
        const page = await ownerPagesAPI.get(pageId);
        set((state) => ({
          pagesById: { ...state.pagesById, [page.id]: page },
          pageLoading: false,
        }));
      } catch (reason) {
        set({ pageLoading: false, pageError: errorText(reason) });
      }
    },

    closeAttachedPage: () => set({ selectedPageId: null, pageError: "" }),

    addPageToLibrary: async (pageId, spaceId, name) => {
      set({ saving: true });
      try {
        const result = await ownerPagesAPI.addToLibrary(pageId, {
          space_id: spaceId,
          ...(name ? { name } : {}),
        });
        set((state) => ({
          pagesById: { ...state.pagesById, [result.page.id]: result.page },
        }));
        return result;
      } finally {
        set({ saving: false });
      }
    },

    selectEvent: (selectedEventId) => set({ selectedEventId }),

    reset: () => {
      edits = [];
      revisions.clear();
      initializedDefaultTz = false;
      set({
        weekStart: startOfWeekDayString(),
        days: 7,
        day: null,
        shape: null,
        visited: [null],
        at: 0,
        settings: null,
        events: [],
        suggestions: [],
        changes: [],
        shortfalls: [],
        pagesById: {},
        selectedEventId: null,
        selectedPageId: null,
        pageLoading: false,
        pageError: "",
        loading: false,
        saving: false,
        error: "",
      });
    },
  }));
}
