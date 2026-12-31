export type CalendarItemKind = "event" | "due_item" | "work_session";

export type UsableHourWindow = {
  /** 0 = Sunday .. 6 = Saturday */
  day: number;
  /** HH:MM in owner's calendar timezone */
  start: string;
  /** HH:MM in owner's calendar timezone */
  end: string;
};

export type CalendarSettingsRecord = {
  timezone: string;
  usable_hours: UsableHourWindow[];
  max_session_minutes: number;
  reminder_minutes_before: number;
  updated_at: string;
};

export type CalendarRecurrence = {
  freq?: "daily" | "weekly" | "monthly" | "yearly";
  interval?: number;
  by_weekday?: number[];
  until?: string | null;
  /** Days (YYYY-MM-DD in the calendar's time zone) whose repeat was removed or became its own item. */
  skip?: string[];
};

/** The reminder of an item that has none of its own, so it goes by the settings. */
export const REMIND_AS_SET = -1;

export type CalendarEventRecord = {
  id: string;
  kind: CalendarItemKind;
  title: string;
  start_at: string | null;
  end_at: string | null;
  due_at: string | null;
  all_day: boolean;
  recurrence: CalendarRecurrence;
  link: string;
  source_site: string;
  source_id: string;
  linked_due_id: string;
  linked_task_id: string;
  attached_page_id: string;
  estimated_minutes: number;
  /** Where it is. */
  location: string;
  /** A tag's number, 1 to 7, or 0 for the color its kind has. */
  color: number;
  /** How long before its start its owner is told: 0 is never, -1 as the settings say. */
  reminder_minutes: number;
  done_at: string | null;
  note: string;
  moved_note: string;
  unscheduled_reason: string;
  created_by_kind: "owner" | "bot";
  created_by_bot_id: string;
  owner_touched_at: string | null;
  last_changed_by: string;
  reminder_sent_at: string | null;
  revision: number;
  trashed_at: string | null;
  created_at: string;
  updated_at: string;
};

export type CalendarChangeRecord = {
  id: string;
  actor_kind: "owner" | "bot" | "server";
  actor_bot_id: string;
  job_id: string;
  note: string;
  before: CalendarEventRecord[];
  after: CalendarEventRecord[];
  state: "applied" | "suggested" | "accepted" | "declined" | "undone";
  created_at: string;
  resolved_at: string | null;
};

export type CalendarShortfall = {
  due_item_id: string;
  title: string;
  due_at: string;
  estimated_minutes: number;
  planned_minutes: number;
  missing_minutes: number;
  reason: string;
};

/** A Space task assigned to the owner. It is changed in its Space, not here. */
export type CalendarAssignedTask = {
  task_id: string;
  space_id: string;
  team_id: string;
  title: string;
  status: string;
  priority: string;
  due_on: string;
  read_only: boolean;
};

export type CalendarUndoResult = {
  change: CalendarChangeRecord;
  /** Items the undo left alone because something newer changed them. */
  skipped: Array<{ event_id: string; title: string; reason: string }>;
};
