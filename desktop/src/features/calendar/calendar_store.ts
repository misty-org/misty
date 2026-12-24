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
  weekStart: DayString;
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
  loadWeek: (
    spaces?: readonly { id: string; name: string }[],
    currentUserId?: string,
  ) => Promise<void>;
  updateSettings: (input: UpdateCalendarSettingsInput) => Promise<CalendarSettingsRecord>;
  createEvent: (input: CreateCalendarEventInput) => Promise<CalendarEventRecord>;
  updateEvent: (eventId: string, input: UpdateCalendarEventInput) => Promise<CalendarEventRecord>;
  toggleSessionComplete: (eventId: string, completed: boolean) => Promise<void>;
  trashEvent: (eventId: string) => Promise<void>;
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

export const useCalendarStore = create<CalendarStoreState>((set, get) => ({
  weekStart: startOfWeekDayString(),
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

  loadWeek: async (spaces = [], currentUserId = "") => {
    set({ loading: true, error: "" });
    const { from, to } = weekRangeIso(get().weekStart);
    try {
      const [range, changes, pages, assignedTasks] = await Promise.all([
        calendarAPI.readRange({ from, to, includeSuggestions: true }),
        calendarAPI.listChanges({ limit: 30 }).catch(() => [] as CalendarChangeRecord[]),
        ownerPagesAPI.list({ limit: 100 }).catch(() => [] as OwnerPageRecord[]),
        listAssignedSpaceTasks(spaces, currentUserId),
      ]);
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
      set({ loading: false, error: errorText(reason) });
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

  toggleSessionComplete: async (eventId, completed) => {
    const existing = get().events.find((item) => item.id === eventId);
    if (!existing) return;
    await get().updateEvent(eventId, {
      done: completed,
      revision: existing.revision,
    });
  },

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
