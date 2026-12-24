import {
  createCalendarApi,
  type CreateCalendarEventInput,
  type UpdateCalendarEventInput,
  type UpdateCalendarSettingsInput,
} from "@misty/work/calendar/calendar_api";
import type {
  CalendarAssignedTask,
  CalendarChangeRecord,
  CalendarEventRecord,
  CalendarSettingsRecord,
  CalendarShortfall,
} from "@misty/work/calendar/calendar_types";
import { createPagesApi } from "@misty/work/pages/pages_api";
import type { OwnerPageRecord } from "@misty/work/pages/page_types";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./reason";
import { keptOnPhone } from "./kept";
import { requirePresenceStepUp } from "./presence_lock";
import { ownerServer } from "./owner_server";

export const calendarApi = createCalendarApi(ownerServer);
export const pagesApi = createPagesApi(ownerServer);

export type DayKey = `${number}-${string}-${string}`;

/** Formats a local Date into a YYYY-MM-DD day key. */
export function formatLocalDayKey(date: Date): DayKey {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

/** Returns the Monday starting the week containing `date`. */
export function startOfWeekDayKey(date: Date = new Date()): DayKey {
  const copy = new Date(date.getFullYear(), date.getMonth(), date.getDate());
  const offset = (copy.getDay() + 6) % 7;
  copy.setDate(copy.getDate() - offset);
  return formatLocalDayKey(copy);
}

function addDayOffset(dayKey: DayKey, deltaDays: number): Date {
  const [y, m, d] = dayKey.split("-").map(Number);
  return new Date(y!, (m ?? 1) - 1, (d ?? 1) + deltaDays);
}

const defaultSettings = (): CalendarSettingsRecord => ({
  timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
  usable_hours: [
    { day: 1, start: "09:00", end: "18:00" },
    { day: 2, start: "09:00", end: "18:00" },
    { day: 3, start: "09:00", end: "18:00" },
    { day: 4, start: "09:00", end: "18:00" },
    { day: 5, start: "09:00", end: "18:00" },
  ],
  max_session_minutes: 90,
  reminder_minutes_before: 15,
  updated_at: new Date(0).toISOString(),
});

type CalendarState = {
  weekStart: DayKey;
  selectedDay: DayKey;
  settings: CalendarSettingsRecord;
  events: CalendarEventRecord[];
  suggestions: CalendarChangeRecord[];
  recentChanges: CalendarChangeRecord[];
  shortfalls: CalendarShortfall[];
  /** Tasks assigned to me in my Spaces, due this week. They are changed in their Space. */
  assignedTasks: CalendarAssignedTask[];
  pagesById: Record<string, OwnerPageRecord>;
  loaded: boolean;
  problem?: string;
  setSelectedDay: (day: DayKey) => void;
  setWeekStart: (weekStart: DayKey) => void;
  loadWeek: (weekStart?: DayKey) => Promise<void>;
  toggleSessionDone: (eventId: string, done: boolean) => Promise<void>;
  moveSession: (eventId: string, startAt: string, endAt: string, movedNote?: string) => Promise<void>;
  createEvent: (input: CreateCalendarEventInput) => Promise<CalendarEventRecord>;
  updateEvent: (eventId: string, input: Omit<UpdateCalendarEventInput, "revision">) => Promise<CalendarEventRecord>;
  saveSettings: (input: Required<UpdateCalendarSettingsInput>) => Promise<void>;
  clearProblem: () => void;
  trashEvent: (eventId: string) => Promise<void>;
  restoreEvent: (eventId: string) => Promise<CalendarEventRecord>;
  acceptSuggestion: (changeId: string) => Promise<void>;
  declineSuggestion: (changeId: string) => Promise<void>;
  /** Answers with what the undo left alone, in words. */
  undoChange: (changeId: string) => Promise<string | undefined>;
  loadPage: (pageId: string) => Promise<OwnerPageRecord>;
  addPageToLibrary: (pageId: string, spaceId: string, name?: string) => Promise<void>;
};

const undoReasons: Record<string, string> = {
  scraped_source_preserved: "it comes from a website",
  modified_by_owner_later: "you changed it since",
};

/** The event as it stands here, whose version the server checks before changing it. */
function known(events: readonly CalendarEventRecord[], eventId: string): CalendarEventRecord {
  const found = events.find((item) => item.id === eventId);
  if (!found) throw new Error("This isn’t on your calendar anymore.");
  return found;
}

function upsertEvent(list: readonly CalendarEventRecord[], saved: CalendarEventRecord): CalendarEventRecord[] {
  const without = list.filter((item) => item.id !== saved.id);
  return saved.trashed_at ? without : [...without, saved];
}

/** Private Misty Calendar store persisted on phone for offline week & day-plan display. */
export const useCalendar = create<CalendarState>()(
  persist(
    (set, get) => ({
      weekStart: startOfWeekDayKey(),
      selectedDay: formatLocalDayKey(new Date()),
      settings: defaultSettings(),
      events: [],
      suggestions: [],
      recentChanges: [],
      shortfalls: [],
      assignedTasks: [],
      pagesById: {},
      loaded: false,
      problem: undefined,

      setSelectedDay: (selectedDay) => set({ selectedDay }),

      clearProblem: () => set({ problem: undefined }),

      setWeekStart: (weekStart) => {
        set({ weekStart });
        void get().loadWeek(weekStart);
      },

      loadWeek: async (targetWeekStart) => {
        const weekStart = targetWeekStart ?? get().weekStart;
        // Include a 1-day buffer on both sides so timezone offsets never clip edge events.
        const from = addDayOffset(weekStart, -1).toISOString();
        const to = addDayOffset(weekStart, 8).toISOString();
        set({ weekStart });
        try {
          const [range, changes] = await Promise.all([
            calendarApi.readRange({ from, to, includeSuggestions: true }),
            calendarApi.listChanges({ limit: 15 }).catch(() => [] as CalendarChangeRecord[]),
          ]);
          const activeEvents = range.events.filter((ev) => !ev.trashed_at);
          const attachedIds = [
            ...new Set(activeEvents.map((ev) => ev.attached_page_id).filter(Boolean)),
          ];
          const knownPages = get().pagesById;
          const missingPageIds = attachedIds.filter((id) => !knownPages[id]);
          let nextPages = knownPages;
          if (missingPageIds.length > 0) {
            const loadedPages = await Promise.allSettled(
              missingPageIds.map((id) => pagesApi.get(id)),
            );
            const added: Record<string, OwnerPageRecord> = {};
            for (const result of loadedPages) {
              if (result.status === "fulfilled") {
                added[result.value.id] = result.value;
              }
            }
            if (Object.keys(added).length > 0) {
              nextPages = { ...knownPages, ...added };
            }
          }
          // The person went to another week meanwhile, which loads its own.
          if (get().weekStart !== weekStart) return;
          set({
            settings: range.settings.timezone ? range.settings : get().settings,
            events: activeEvents,
            suggestions: range.suggestions.filter((item) => item.state === "suggested"),
            recentChanges: changes.filter((item) => item.state === "applied" || item.state === "accepted"),
            shortfalls: range.shortfalls,
            assignedTasks: range.assigned_tasks,
            pagesById: nextPages,
            loaded: true,
            problem: undefined,
          });
        } catch (reason) {
          if (get().weekStart === weekStart) set({ problem: reasonOf(reason) });
        }
      },

      toggleSessionDone: async (eventId, done) => {
        const existing = known(get().events, eventId);
        const optimistic: CalendarEventRecord = {
          ...existing,
          done_at: done ? new Date().toISOString() : null,
        };
        set((state) => ({ events: upsertEvent(state.events, optimistic) }));
        try {
          const saved = await calendarApi.updateEvent(eventId, { done, revision: existing.revision });
          set((state) => ({ events: upsertEvent(state.events, saved), problem: undefined }));
          void get().loadWeek();
        } catch (reason) {
          set((state) => ({ events: upsertEvent(state.events, existing) }));
          void get().loadWeek();
          throw reason;
        }
      },

      moveSession: async (eventId, startAt, endAt, movedNote) => {
        await get().updateEvent(eventId, {
          start_at: startAt,
          end_at: endAt,
          ...(movedNote !== undefined ? { moved_note: movedNote } : {}),
        });
      },

      updateEvent: async (eventId, input) => {
        const existing = known(get().events, eventId);
        try {
          const saved = await calendarApi.updateEvent(eventId, { ...input, revision: existing.revision });
          set((state) => ({ events: upsertEvent(state.events, saved), problem: undefined }));
          return saved;
        } finally {
          // After a change made elsewhere, the newest version has to be here before trying again.
          void get().loadWeek();
        }
      },

      saveSettings: async (input) => {
        const settings = await calendarApi.updateSettings(input);
        set({ settings });
        void get().loadWeek();
      },

      createEvent: async (input) => {
        const created = await calendarApi.createEvent(input);
        set((state) => ({ events: upsertEvent(state.events, created), problem: undefined }));
        void get().loadWeek();
        return created;
      },

      trashEvent: async (eventId) => {
        await calendarApi.trashEvent(eventId);
        set((state) => ({
          events: state.events.filter((item) => item.id !== eventId),
          problem: undefined,
        }));
        void get().loadWeek();
      },

      restoreEvent: async (eventId) => {
        const restored = await calendarApi.restoreEvent(eventId);
        set((state) => ({ events: upsertEvent(state.events, restored), problem: undefined }));
        void get().loadWeek();
        return restored;
      },

      acceptSuggestion: async (changeId) => {
        await calendarApi.acceptSuggestion(changeId);
        await get().loadWeek();
      },

      declineSuggestion: async (changeId) => {
        await calendarApi.declineSuggestion(changeId);
        await get().loadWeek();
      },

      undoChange: async (changeId) => {
        const { skipped } = await calendarApi.undoChange(changeId);
        await get().loadWeek();
        if (!skipped.length) return undefined;
        return `Left alone: ${skipped.map(({ title, reason }) => `${title} (${undoReasons[reason] ?? "it changed since"})`).join(", ")}.`;
      },

      loadPage: async (pageId) => {
        const page = await pagesApi.get(pageId);
        set((state) => ({ pagesById: { ...state.pagesById, [page.id]: page } }));
        return page;
      },

      addPageToLibrary: async (pageId, spaceId, name) => {
        await requirePresenceStepUp("Add this private page to a Space Library");
        const result = await pagesApi.addToLibrary(pageId, { space_id: spaceId, name });
        set((state) => ({
          pagesById: { ...state.pagesById, [result.page.id]: result.page },
        }));
      },
    }),
    {
      name: "calendar-week",
      storage: keptOnPhone(),
      partialize: ({
        weekStart,
        settings,
        events,
        suggestions,
        recentChanges,
        shortfalls,
        assignedTasks,
        pagesById,
      }) => ({
        weekStart,
        settings,
        events,
        suggestions,
        recentChanges,
        shortfalls,
        assignedTasks,
        pagesById,
      }),
      version: 1,
      // Kept rows from before had fields the server leaves out missing, so they are asked again.
      migrate: () => ({}) as CalendarState,
    },
  ),
);
