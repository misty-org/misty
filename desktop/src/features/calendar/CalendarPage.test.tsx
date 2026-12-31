import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TooltipProvider } from "@misty-ui/desktop";
import type {
  CalendarChangeRecord,
  CalendarEventRecord,
  CalendarSettingsRecord,
  CalendarShortfall,
} from "@misty/work/calendar/calendarTypes";
import type { OwnerPageRecord } from "@misty/work/pages/pageTypes";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  calendarAPI: {
    getSettings: vi.fn(),
    updateSettings: vi.fn(),
    readRange: vi.fn(),
    availability: vi.fn(),
    createEvent: vi.fn(),
    updateEvent: vi.fn(),
    trashEvent: vi.fn(),
    restoreEvent: vi.fn(),
    listChanges: vi.fn(),
    acceptSuggestion: vi.fn(),
    declineSuggestion: vi.fn(),
    undoChange: vi.fn(),
  },
  ownerPagesAPI: {
    list: vi.fn(),
    get: vi.fn(),
    create: vi.fn(),
    update: vi.fn(),
    trash: vi.fn(),
    restore: vi.fn(),
    addToLibrary: vi.fn(),
  },
}));

vi.mock("./api/calendarApi", () => ({
  calendarAPI: mocks.calendarAPI,
  ownerPagesAPI: mocks.ownerPagesAPI,
}));

import { CalendarPage } from "./CalendarPage";
import { useCalendarStore } from "./calendarStore";
import type { CalendarPageProps, CalendarTask } from "./calendarTasks";
import { planTask } from "./planTask";

const settings: CalendarSettingsRecord = {
  timezone: "UTC",
  usable_hours: [
    { day: 1, start: "09:00", end: "18:00" },
    { day: 2, start: "09:00", end: "18:00" },
    { day: 3, start: "09:00", end: "18:00" },
  ],
  max_session_minutes: 90,
  reminder_minutes_before: 15,
  updated_at: "2026-12-20T00:00:00Z",
};

const sessionEvent: CalendarEventRecord = {
  id: "ev-session-1",
  kind: "work_session",
  title: "Draft lab report",
  start_at: "2026-12-21T10:00:00Z",
  end_at: "2026-12-21T11:30:00Z",
  due_at: null,
  all_day: false,
  recurrence: {},
  link: "",
  source_site: "",
  source_id: "",
  linked_due_id: "ev-due-1",
  linked_task_id: "",
  attached_page_id: "page-1",
  estimated_minutes: 90,
  location: "",
  color: 0,
  reminder_minutes: -1,
  done_at: null,
  note: "Focus on methodology section",
  moved_note: "Moved from Sunday evening",
  unscheduled_reason: "",
  created_by_kind: "bot",
  created_by_bot_id: "Study Bot",
  owner_touched_at: null,
  last_changed_by: "bot",
  reminder_sent_at: null,
  revision: 2,
  trashed_at: null,
  created_at: "2026-12-20T09:00:00Z",
  updated_at: "2026-12-20T09:00:00Z",
};

const dueEvent: CalendarEventRecord = {
  ...sessionEvent,
  id: "ev-due-1",
  kind: "due_item",
  title: "Physics lab due",
  start_at: null,
  end_at: null,
  due_at: "2026-12-22T17:00:00Z",
  attached_page_id: "",
  moved_note: "",
  estimated_minutes: 180,
};

const shortfall: CalendarShortfall = {
  due_item_id: "ev-due-1",
  title: "Physics lab due",
  due_at: "2026-12-22T17:00:00Z",
  estimated_minutes: 180,
  planned_minutes: 90,
  missing_minutes: 90,
  reason: "Not enough free usable hours before Tuesday 17:00.",
};

const suggestion: CalendarChangeRecord = {
  id: "chg-sug-1",
  actor_kind: "bot",
  actor_bot_id: "Study Bot",
  job_id: "job-1",
  note: "Add 90m review block on Tuesday morning",
  before: [],
  after: [sessionEvent],
  state: "suggested",
  created_at: "2026-12-21T08:00:00Z",
  resolved_at: null,
};

const appliedChange: CalendarChangeRecord = {
  id: "chg-app-1",
  actor_kind: "bot",
  actor_bot_id: "Study Bot",
  job_id: "job-0",
  note: "Scheduled lab report draft",
  before: [],
  after: [sessionEvent],
  state: "applied",
  created_at: "2026-12-20T18:00:00Z",
  resolved_at: "2026-12-20T18:00:00Z",
};

const ownerPage: OwnerPageRecord = {
  id: "page-1",
  bot_id: "Study Bot",
  job_id: "job-0",
  title: "Lab report study guide",
  body: "## Key formulas\nF = m * a",
  sources: [
    {
      title: "Course notes",
      url: "https://canvas.example/lab",
      checked_at: "2026-12-20T09:00:00Z",
    },
  ],
  not_checked: ["Appendix B figures"],
  origin: "website",
  source_detail: "canvas.example",
  taint_private: true,
  taint_outside: true,
  published_artifact_id: "",
  published_space_id: "",
  revision: 1,
  trashed_at: null,
  created_at: "2026-12-20T09:00:00Z",
  updated_at: "2026-12-20T09:00:00Z",
};

const review: CalendarTask = {
  id: "task-9",
  key: "CS-9",
  title: "Review PR #42",
  place: "CS 101",
  due: "2026-12-23",
  mine: true,
};

const sidebar = document.createElement("div");
const renderCalendar = (props: Partial<CalendarPageProps> = {}) => {
  document.body.append(sidebar);
  const page = {
    onOpenTask: vi.fn(),
    onPlaceTask: vi.fn(async () => {}),
    onPlanTask: vi.fn(),
    onDone: vi.fn(),
  };
  render(
    <TooltipProvider shortcutHints={false}>
      <CalendarPage
        tasks={[review]}
        spaces={[{ id: "space-school", name: "CS 101" }]}
        openTaskId={null}
        sidebarSlot={sidebar}
        {...page}
        {...props}
      />
    </TooltipProvider>,
  );
  return page;
};

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  useCalendarStore.getState().reset();
  useCalendarStore.getState().setRange("2026-12-21", 7);

  mocks.calendarAPI.readRange.mockResolvedValue({
    settings,
    events: [sessionEvent, dueEvent],
    suggestions: [suggestion],
    shortfalls: [shortfall],
  });
  mocks.calendarAPI.listChanges.mockResolvedValue([appliedChange]);
  mocks.ownerPagesAPI.list.mockResolvedValue([ownerPage]);
  mocks.ownerPagesAPI.get.mockResolvedValue(ownerPage);
});

afterEach(() => {
  cleanup();
});

describe("CalendarPage", () => {
  it("renders week grid, shortfalls, tasks that are due, work sessions, suggestions, and Bot history Undo", async () => {
    mocks.calendarAPI.updateEvent.mockResolvedValue({
      ...sessionEvent,
      done_at: "2026-12-21T11:30:00Z",
      revision: 3,
    });
    mocks.calendarAPI.acceptSuggestion.mockResolvedValue({ ...suggestion, state: "accepted" });
    mocks.calendarAPI.undoChange.mockResolvedValue({ ...appliedChange, state: "undone" });

    renderCalendar();

    expect(await screen.findByText("What won't fit")).toBeTruthy();
    expect(screen.getByText("Draft lab report")).toBeTruthy();
    expect(screen.getByText("Moved from Sunday evening")).toBeTruthy();
    expect(screen.getByText("CS-9 Review PR #42")).toBeTruthy();

    fireEvent.click(screen.getByRole("checkbox", { name: "Mark Draft lab report complete" }));
    await waitFor(() =>
      expect(mocks.calendarAPI.updateEvent).toHaveBeenCalledWith("ev-session-1", {
        done: true,
        revision: 2,
      }),
    );

    expect(screen.getByText("Add 90m review block on Tuesday morning")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Accept" }));
    await waitFor(() =>
      expect(mocks.calendarAPI.acceptSuggestion).toHaveBeenCalledWith("chg-sug-1"),
    );

    expect(screen.getByText("Scheduled lab report draft")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(mocks.calendarAPI.undoChange).toHaveBeenCalledWith("chg-app-1"));
  });

  it("opens attached private pages and confirms Add to Library before publishing", async () => {
    mocks.ownerPagesAPI.addToLibrary.mockResolvedValue({
      page: { ...ownerPage, published_artifact_id: "art-1", published_space_id: "space-school" },
      artifact_id: "art-1",
      space_id: "space-school",
    });

    renderCalendar();

    const openPageBtn = await screen.findByRole("button", { name: "Open Lab report study guide" });
    fireEvent.click(openPageBtn);

    expect(await screen.findByText("Appendix B figures")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Add to Library" }));

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/copies this private page/i)).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Add to Library" }));

    await waitFor(() =>
      expect(mocks.ownerPagesAPI.addToLibrary).toHaveBeenCalledWith("page-1", {
        space_id: "space-school",
        name: "Lab report study guide.md",
      }),
    );
  });

  it("saves a new item by itself, with nothing to press", async () => {
    mocks.calendarAPI.createEvent.mockImplementation(async (input: { id: string }) => ({
      ...sessionEvent,
      ...input,
      revision: 1,
    }));

    renderCalendar();

    await screen.findByText("Draft lab report");
    fireEvent.click(screen.getByRole("button", { name: "New item" }));
    const title = await screen.findByRole("textbox", { name: "Title" });
    expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();

    fireEvent.change(title, { target: { value: "Call Ana" } });
    await waitFor(() =>
      expect(mocks.calendarAPI.createEvent).toHaveBeenCalledWith(
        expect.objectContaining({ title: "Call Ana" }),
      ),
    );
    expect(mocks.calendarAPI.createEvent).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("textbox", { name: "Title" })).toBe(title);
  });

  it("checks off one repeat and leaves the others", async () => {
    const recurrence = { freq: "daily" as const, interval: 1 };
    const repeating = { ...sessionEvent, recurrence };
    mocks.calendarAPI.readRange.mockResolvedValue({
      settings,
      events: [repeating],
      suggestions: [],
      shortfalls: [],
    });
    mocks.calendarAPI.createEvent.mockImplementation(async (input: { id: string }) => ({
      ...sessionEvent,
      ...input,
      revision: 1,
    }));
    mocks.calendarAPI.updateEvent.mockImplementation(async (id: string, input: object) => ({
      ...repeating,
      id,
      ...input,
    }));

    renderCalendar();

    const boxes = await screen.findAllByRole("checkbox", {
      name: "Mark Draft lab report complete",
    });
    fireEvent.click(boxes[0]!);
    await waitFor(() =>
      expect(mocks.calendarAPI.createEvent).toHaveBeenCalledWith(
        expect.objectContaining({ start_at: "2026-12-21T10:00:00.000Z", recurrence: {} }),
      ),
    );
    await waitFor(() =>
      expect(mocks.calendarAPI.updateEvent).toHaveBeenCalledWith("ev-session-1", {
        recurrence: { ...recurrence, skip: ["2026-12-21"] },
        revision: 2,
      }),
    );
  });

  it("saves usable hours settings as they change", async () => {
    mocks.calendarAPI.updateSettings.mockResolvedValue({
      ...settings,
      timezone: "America/Los_Angeles",
    });

    renderCalendar();

    await screen.findByText("Draft lab report");
    fireEvent.click(screen.getByRole("button", { name: "Usable hours" }));
    const dialog = await screen.findByRole("dialog");

    fireEvent.click(within(dialog).getByRole("button", { name: /^Time zone/ }));
    fireEvent.click(await screen.findByRole("option", { name: /Los Angeles/ }));

    await waitFor(() =>
      expect(mocks.calendarAPI.updateSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          timezone: "America/Los_Angeles",
          max_session_minutes: 90,
          reminder_minutes_before: 15,
        }),
      ),
    );
  });

  it("opens a task where its page does, and lists the person's own that have no time yet", async () => {
    const mine = {
      ...review,
      id: "task-10",
      key: "CS-10",
      title: "Read chapter 4",
      due: undefined,
    };
    const theirs = { ...mine, id: "task-11", key: "CS-11", title: "Not mine", mine: false };
    const page = renderCalendar({ tasks: [review, mine, theirs] });

    fireEvent.click(await screen.findByText("CS-9 Review PR #42"));
    expect(page.onOpenTask).toHaveBeenLastCalledWith("task-9");

    expect(screen.getByText("Read chapter 4")).toBeTruthy();
    expect(screen.queryByText("Not mine")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Plan time for CS-10/ }));
    expect(page.onPlanTask).toHaveBeenCalledExactlyOnceWith("task-10");
  });

  it("draws other people's tasks only once they are asked for", async () => {
    renderCalendar({ tasks: [{ ...review, mine: false }] });
    await screen.findByText("Draft lab report");
    expect(screen.queryByText("CS-9 Review PR #42")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Everyone's tasks" }));
    expect(await screen.findByText("CS-9 Review PR #42")).toBeTruthy();
  });

  it("deletes an item and tells the page how to bring it back", async () => {
    mocks.calendarAPI.trashEvent.mockResolvedValue({ ...sessionEvent, trashed_at: "now" });
    mocks.calendarAPI.restoreEvent.mockResolvedValue(sessionEvent);
    const page = renderCalendar();
    fireEvent.click(await screen.findByText("Draft lab report"));
    fireEvent.keyDown(await screen.findByRole("button", { name: "Item actions" }), {
      key: "Enter",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
    await waitFor(() =>
      expect(page.onDone).toHaveBeenCalledWith("Deleted Draft lab report", expect.any(Function)),
    );
    await page.onDone.mock.calls[0]![1]();
    expect(mocks.calendarAPI.restoreEvent).toHaveBeenCalledWith("ev-session-1");
  });
});

describe("planTask", () => {
  const now = Date.parse("2026-12-21T12:00:00Z");
  const slot = (start: string, end: string, minutes: number) => ({
    start_at: `2026-12-21T${start}:00Z`,
    end_at: `2026-12-21T${end}:00Z`,
    minutes,
  });

  it("puts a session for the task in the first free time, and takes it away again", async () => {
    mocks.calendarAPI.availability.mockResolvedValue({
      timezone: "UTC",
      slots: [slot("12:15", "12:45", 30), slot("13:00", "15:00", 120)],
    });
    mocks.calendarAPI.createEvent.mockImplementation(async (input: { id?: string }) => ({
      ...sessionEvent,
      ...input,
      id: input.id ?? "made",
    }));
    mocks.calendarAPI.trashEvent.mockResolvedValue(sessionEvent);
    const { when, undo } = await planTask(
      { id: "task-9", title: "Review PR #42", due_on: "2026-12-23" },
      now,
    );
    expect(when).toMatch(/Dec 21|21 Dec/);
    expect(mocks.calendarAPI.createEvent).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "work_session",
        title: "Review PR #42",
        linked_task_id: "task-9",
        start_at: "2026-12-21T13:00:00.000Z",
        end_at: "2026-12-21T14:00:00.000Z",
      }),
    );
    await undo();
    expect(mocks.calendarAPI.trashEvent).toHaveBeenCalledOnce();
  });

  it("says so when nothing is free", async () => {
    mocks.calendarAPI.availability.mockResolvedValue({ timezone: "UTC", slots: [] });
    await expect(planTask({ id: "task-9", title: "Review PR #42" }, now)).rejects.toThrow(
      "There is no free time in the next two weeks.",
    );
    expect(mocks.calendarAPI.createEvent).not.toHaveBeenCalled();
  });
});
