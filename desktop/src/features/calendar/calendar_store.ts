import { create } from "zustand";
import type { DayString } from "@misty/ui";
import type {
  CalendarChangeRecord,
  CalendarEventRecord,
  CalendarSettingsRecord,
  CalendarShortfall,
} from "@misty/work/calendar/calendar_types";
import type { OwnerPageRecord } from "@misty/work/pages/page_types";
import {
  calendarAPI,
  listAssignedSpaceTasks,
  ownerPagesAPI,
  type AddPageToLibraryResult,
  type AssignedSpaceTaskItem,
  type CreateCalendarEventInput,
  type UpdateCalendarEventInput,
  type UpdateCalendarSettingsInput,
} from "./api/calendar_api";
import { startOfWeekDayString, weekRangeIso } from "./calendar_grid_adapter";
import { errorText } from "@/shared/lib/format";

export type SelectedCalendarItem =
  { kind: "event"; eventId: string } | { kind: "assigned_task"; task: AssignedSpaceTaskItem };

interface CalendarStoreState {
  /** The first day of the range that is loaded and drawn. */
  weekStart: DayString;
  /** How many days the range covers. */
  days: number;
  /** The day the calendar is on, once it has been moved. */
  day: DayString | null;
  settings: CalendarSettingsRecord | null;
  events: CalendarEventRecord[];
  assignedTasks: AssignedSpaceTaskItem[];
  suggestions: CalendarChangeRecord[];
  changes: CalendarChangeRecord[];
  shortfalls: CalendarShortfall[];
  pagesById: Record<string, OwnerPageRecord>;
  selectedItem: SelectedCalendarItem | null;
  selectedPageId: string | null;
  pageLoading: boolean;
  pageError: string;
  loading: boolean;
  saving: boolean;
  error: string;
  setWeekStart: (weekStart: DayString) => void;
  setDay: (day: DayString) => void;
  setRange: (from: DayString, days: number) => void;
  /** Loads the range. Without arguments it asks again for the Spaces and person it last had. */
  loadWeek: (
    spaces?: readonly { id: string; name: string }[],
    currentUserId?: string,
  ) => Promise<void>;
  updateSettings: (input: UpdateCalendarSettingsInput) => Promise<CalendarSettingsRecord>;
  createEvent: (input: CreateCalendarEventInput) => Promise<CalendarEventRecord>;
  updateEvent: (eventId: string, input: UpdateCalendarEventInput) => Promise<CalendarEventRecord>;
  /** Shows a change at once and saves it, one after another, each on the revision before it. */
  patchEvent: (eventId: string, input: Omit<UpdateCalendarEventInput, "revision">) => Promise<void>;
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
  selectAssignedTask: (task: AssignedSpaceTaskItem | null) => void;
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

type LoadFor = { spaces: readonly { id: string; name: string }[]; userId: string };
let loadedFor: LoadFor = { spaces: [], userId: "" };
let loads = 0;
let writes: Promise<unknown> = Promise.resolve();

export const useCalendarStore = create<CalendarStoreState>((set, get) => ({
  weekStart: startOfWeekDayString(),
  days: 7,
  day: null,
  settings: null,
  events: [],
  assignedTasks: [],
  suggestions: [],
  changes: [],
  shortfalls: [],
  pagesById: {},
  selectedItem: null,
  selectedPageId: null,
  pageLoading: false,
  pageError: "",
  loading: false,
  saving: false,
  error: "",

  setWeekStart: (weekStart) => set({ weekStart }),
  setDay: (day) => set({ day }),
  setRange: (weekStart, days) => set({ weekStart, days }),

  loadWeek: async (spaces = loadedFor.spaces, currentUserId = loadedFor.userId) => {
    loadedFor = { spaces, userId: currentUserId };
    loads += 1;
    const load = loads;
    set({ loading: true, error: "" });
    const { from, to } = weekRangeIso(get().weekStart, get().days);
    try {
      const [range, changes, pages, assignedTasks] = await Promise.all([
        calendarAPI.readRange({ from, to, includeSuggestions: true }),
        calendarAPI.listChanges({ limit: 30 }).catch(() => [] as CalendarChangeRecord[]),
        ownerPagesAPI.list({ limit: 100 }).catch(() => [] as OwnerPageRecord[]),
        listAssignedSpaceTasks(spaces, currentUserId),
      ]);
      // Moving on quickly leaves earlier weeks still loading; only the last one asked for counts.
      if (load !== loads) return;
      const pagesById: Record<string, OwnerPageRecord> = { ...get().pagesById };
      for (const page of pages) pagesById[page.id] = page;
      set({
        settings: range.settings,
        events: range.events ?? [],
        suggestions: (range.suggestions ?? []).filter((item) => item.state === "suggested"),
        shortfalls: range.shortfalls ?? [],
        changes,
        pagesById,
        assignedTasks,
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
      return updated;
    } finally {
      set({ saving: false });
    }
  },

  createEvent: async (input) => {
    set({ saving: true });
    try {
      const created = await calendarAPI.createEvent(input);
      set((state) => ({
        events: upsertEvent(state.events, created),
        selectedItem: { kind: "event", eventId: created.id },
      }));
      return created;
    } finally {
      set({ saving: false });
    }
  },

  updateEvent: async (eventId, input) => {
    set({ saving: true });
    try {
      const updated = await calendarAPI.updateEvent(eventId, input);
      set((state) => ({
        events: upsertEvent(state.events, updated),
      }));
      return updated;
    } finally {
      set({ saving: false });
    }
  },

  patchEvent: (eventId, input) => {
    const { done, ...fields } = input;
    set((state) => ({
      events: state.events.map((item) =>
        item.id === eventId
          ? {
              ...item,
              ...fields,
              ...(done === undefined ? {} : { done_at: done ? new Date().toISOString() : null }),
            }
          : item,
      ),
    }));
    const write = writes.then(async () => {
      const existing = get().events.find((item) => item.id === eventId);
      if (!existing) return;
      try {
        await get().updateEvent(eventId, { ...input, revision: existing.revision });
      } catch (reason) {
        // What is on screen was never saved, so show what the server has.
        await get().loadWeek();
        throw reason;
      }
    });
    writes = write.catch(() => undefined);
    return write;
  },

  toggleSessionComplete: (eventId, completed) => get().patchEvent(eventId, { done: completed }),

  trashEvent: async (eventId) => {
    set({ saving: true });
    try {
      await calendarAPI.trashEvent(eventId);
      set((state) => ({
        events: state.events.filter((item) => item.id !== eventId),
        selectedItem:
          state.selectedItem?.kind === "event" && state.selectedItem.eventId === eventId
            ? null
            : state.selectedItem,
      }));
    } finally {
      set({ saving: false });
    }
  },

  restoreEvent: async (eventId) => {
    const restored = await calendarAPI.restoreEvent(eventId);
    set((state) => ({ events: upsertEvent(state.events, restored) }));
  },

  acceptSuggestion: async (changeId) => {
    set({ saving: true });
    try {
      await calendarAPI.acceptSuggestion(changeId);
      await get().loadWeek();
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
      await get().loadWeek();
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

  selectEvent: (eventId) => set({ selectedItem: eventId ? { kind: "event", eventId } : null }),

  selectAssignedTask: (task) =>
    set({ selectedItem: task ? { kind: "assigned_task", task } : null }),

  reset: () =>
    set({
      weekStart: startOfWeekDayString(),
      days: 7,
      day: null,
      settings: null,
      events: [],
      assignedTasks: [],
      suggestions: [],
      changes: [],
      shortfalls: [],
      pagesById: {},
      selectedItem: null,
      selectedPageId: null,
      pageLoading: false,
      pageError: "",
      loading: false,
      saving: false,
      error: "",
    }),
}));
