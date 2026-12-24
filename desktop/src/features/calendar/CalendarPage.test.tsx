import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import type {
  CalendarChangeRecord,
  CalendarEventRecord,
  CalendarSettingsRecord,
  CalendarShortfall,
} from "@misty/work/calendar/calendar_types";
import type { OwnerPageRecord } from "@misty/work/pages/page_types";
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
    applyChange: vi.fn(),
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
  listAssignedSpaceTasks: vi.fn(),
}));

vi.mock("./api/calendar_api", () => ({
  calendarAPI: mocks.calendarAPI,
  ownerPagesAPI: mocks.ownerPagesAPI,
  listAssignedSpaceTasks: mocks.listAssignedSpaceTasks,
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "user-1", username: "alex" } }),
}));
vi.mock("@/features/spaces", () => ({
  useSpacesStore: (selector: (state: { spaces: Array<{ id: string; name: string }> }) => unknown) =>
    selector({
      spaces: [{ id: "space-school", name: "CS 101" }],
    }),
}));

import { CalendarPage } from "./CalendarPage";
import { useCalendarStore } from "./calendar_store";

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

beforeEach(() => {
  vi.clearAllMocks();
  useCalendarStore.getState().reset();
  useCalendarStore.getState().setWeekStart("2026-12-21");

  mocks.calendarAPI.readRange.mockResolvedValue({
    settings,
    events: [sessionEvent, dueEvent],
    suggestions: [suggestion],
    shortfalls: [shortfall],
  });
  mocks.calendarAPI.listChanges.mockResolvedValue([appliedChange]);
  mocks.ownerPagesAPI.list.mockResolvedValue([ownerPage]);
  mocks.ownerPagesAPI.get.mockResolvedValue(ownerPage);
  mocks.listAssignedSpaceTasks.mockResolvedValue([
    {
      id: "task-9",
      key: "CS-9",
      title: "Review PR #42",
      spaceId: "space-school",
      spaceName: "CS 101",
      dueDate: "2026-12-23",
      status: "in_progress",
      priority: "high",
    },
  ]);
});

afterEach(() => {
  cleanup();
});

describe("CalendarPage", () => {
  it("renders week grid, shortfalls, read-only assigned Space tasks, work sessions, suggestions, and Bot history Undo", async () => {
    mocks.calendarAPI.updateEvent.mockResolvedValue({
      ...sessionEvent,
      done_at: "2026-12-21T11:30:00Z",
      revision: 3,
    });
    mocks.calendarAPI.acceptSuggestion.mockResolvedValue({ ...suggestion, state: "accepted" });
    mocks.calendarAPI.undoChange.mockResolvedValue({ ...appliedChange, state: "undone" });

    render(
      <TooltipProvider shortcutHints={false}>
        <CalendarPage />
      </TooltipProvider>,
    );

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

    render(
      <TooltipProvider shortcutHints={false}>
        <CalendarPage />
      </TooltipProvider>,
    );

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

  it("edits and saves usable hours settings", async () => {
    mocks.calendarAPI.updateSettings.mockResolvedValue({
      ...settings,
      timezone: "America/Los_Angeles",
    });

    render(
      <TooltipProvider shortcutHints={false}>
        <CalendarPage />
      </TooltipProvider>,
    );

    await screen.findByText("Draft lab report");
    fireEvent.click(screen.getByRole("button", { name: "Usable hours" }));
    const dialog = await screen.findByRole("dialog");

    fireEvent.change(within(dialog).getByLabelText("Timezone"), {
      target: { value: "America/Los_Angeles" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save settings" }));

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
});
