import type { ServerRequest } from "../conversation/conversations_api";
import { wireList, wireMaybe, wireNumber, wireOf, wireText } from "../wire_fields";
import type {
  CalendarAssignedTask,
  CalendarChangeRecord,
  CalendarUndoResult,
  CalendarEventRecord,
  CalendarItemKind,
  CalendarRecurrence,
  CalendarSettingsRecord,
  CalendarShortfall,
  UsableHourWindow,
} from "./calendar_types";

export interface UpdateCalendarSettingsInput {
  timezone?: string;
  usable_hours?: UsableHourWindow[];
  max_session_minutes?: number;
  reminder_minutes_before?: number;
}

export interface CalendarRangeResponse {
  /** Authoritative server UTC timestamp when the range was generated. */
  server_time?: string;
  settings: CalendarSettingsRecord;
  events: CalendarEventRecord[];
  suggestions: CalendarChangeRecord[];
  shortfalls: CalendarShortfall[];
  /** Tasks assigned to the owner in their Spaces, due in the same days. */
  assigned_tasks: CalendarAssignedTask[];
}

export interface CalendarAvailabilitySlot {
  start_at: string;
  end_at: string;
  minutes: number;
}

export interface CalendarAvailabilityResponse {
  timezone: string;
  slots: CalendarAvailabilitySlot[];
}

export interface CreateCalendarEventInput {
  /** The item's id, made here so it can be shown and changed before the server answers. */
  id?: string;
  kind: CalendarItemKind;
  title: string;
  start_at?: string | null;
  end_at?: string | null;
  due_at?: string | null;
  all_day?: boolean;
  recurrence?: CalendarRecurrence;
  link?: string;
  source_site?: string;
  source_id?: string;
  linked_due_id?: string;
  linked_task_id?: string;
  attached_page_id?: string;
  estimated_minutes?: number;
  note?: string;
}

export interface UpdateCalendarEventInput {
  title?: string;
  start_at?: string | null;
  end_at?: string | null;
  due_at?: string | null;
  all_day?: boolean;
  recurrence?: CalendarRecurrence;
  link?: string;
  linked_due_id?: string;
  linked_task_id?: string;
  attached_page_id?: string;
  estimated_minutes?: number;
  done?: boolean;
  note?: string;
  moved_note?: string;
  unscheduled_reason?: string;
  revision: number;
}

export interface CalendarChangeItemInput {
  op: "create" | "update" | "trash";
  event_id?: string;
  kind?: CalendarItemKind;
  title?: string;
  start_at?: string | null;
  end_at?: string | null;
  due_at?: string | null;
  all_day?: boolean;
  recurrence?: CalendarRecurrence;
  linked_due_id?: string;
  attached_page_id?: string;
  estimated_minutes?: number;
  note?: string;
  moved_note?: string;
  revision?: number;
}

export interface CalendarEventWriteResult {
  event: CalendarEventRecord;
  applied: boolean;
  suggested_change?: CalendarChangeRecord | null;
}

export function calendarEventOf(value: unknown): CalendarEventRecord {
  const raw = wireOf(value);
  return {
    ...(raw as CalendarEventRecord),
    start_at: wireMaybe(raw.start_at),
    end_at: wireMaybe(raw.end_at),
    due_at: wireMaybe(raw.due_at),
    all_day: raw.all_day === true,
    recurrence: wireOf(raw.recurrence ?? raw.recurrence_json) as CalendarRecurrence,
    link: wireText(raw.link),
    source_site: wireText(raw.source_site),
    source_id: wireText(raw.source_id),
    linked_due_id: wireText(raw.linked_due_id),
    linked_task_id: wireText(raw.linked_task_id),
    attached_page_id: wireText(raw.attached_page_id),
    estimated_minutes: wireNumber(raw.estimated_minutes),
    done_at: wireMaybe(raw.done_at),
    note: wireText(raw.note),
    moved_note: wireText(raw.moved_note),
    unscheduled_reason: wireText(raw.unscheduled_reason),
    created_by_bot_id: wireText(raw.created_by_bot_id),
    owner_touched_at: wireMaybe(raw.owner_touched_at),
    last_changed_by: wireText(raw.last_changed_by),
    reminder_sent_at: wireMaybe(raw.reminder_sent_at),
    trashed_at: wireMaybe(raw.trashed_at),
  };
}

export function calendarChangeOf(value: unknown): CalendarChangeRecord {
  const raw = wireOf(value);
  return {
    ...(raw as CalendarChangeRecord),
    actor_bot_id: wireText(raw.actor_bot_id),
    job_id: wireText(raw.job_id),
    note: wireText(raw.note),
    before: wireList(raw.before, raw.before_json).map(calendarEventOf),
    after: wireList(raw.after, raw.after_json).map(calendarEventOf),
    resolved_at: wireMaybe(raw.resolved_at),
  };
}

function settingsOf(value: unknown): CalendarSettingsRecord {
  const raw = wireOf(value);
  return { ...(raw as CalendarSettingsRecord), usable_hours: wireList(raw.usable_hours) };
}

/** The server lists every estimated due item; only the ones that do not fit are shortfalls. */
function shortfallsOf(value: unknown): CalendarShortfall[] {
  return wireList(value)
    .map(wireOf)
    .filter((raw) => raw.fits !== true)
    .map((raw) => {
      const free = wireNumber(raw.free_usable_minutes);
      const late = Date.parse(wireText(raw.due_at)) <= Date.now();
      return {
        ...(raw as CalendarShortfall),
        missing_minutes: wireNumber(raw.missing_minutes ?? raw.shortfall_minutes),
        reason:
          wireText(raw.reason) ||
          (late
            ? "Due time has already passed."
            : free === 0
              ? "No usable hours left before this deadline."
              : `Only ${free} usable minutes available before this deadline.`),
      };
    });
}

function unwrapEventWrite(value: unknown): CalendarEventWriteResult {
  const res = wireOf(value);
  if (!res.event) return { event: calendarEventOf(value), applied: true };
  return {
    event: calendarEventOf(res.event),
    applied: res.applied !== false,
    ...(res.suggested_change ? { suggested_change: calendarChangeOf(res.suggested_change) } : {}),
  };
}

function serializeChangeItem(item: CalendarChangeItemInput) {
  const { event_id, recurrence, revision, ...rest } = item;
  return {
    ...rest,
    ...(event_id !== undefined ? { id: event_id } : {}),
    ...(recurrence !== undefined ? { recurrence_json: recurrence } : {}),
    ...(revision !== undefined ? { expected_revision: revision } : {}),
  };
}

const send = (method: string, body: unknown, headers?: Record<string, string>) => ({
  method,
  body: JSON.stringify(body),
  ...(headers ? { headers } : {}),
});

function buildQuery(params: Record<string, string | number | boolean | undefined> = {}): string {
  const parts = Object.entries(params)
    .filter(([, value]) => value !== undefined && value !== "" && value !== false)
    .map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

const basePath = "/me/calendar";

export function createCalendarApi(request: ServerRequest) {
  const createEventResult = async (
    input: CreateCalendarEventInput,
  ): Promise<CalendarEventWriteResult> => {
    const { recurrence, ...rest } = input;
    return unwrapEventWrite(
      await request<unknown>(
        `${basePath}/events`,
        send("POST", {
          ...rest,
          ...(recurrence !== undefined ? { recurrence_json: recurrence } : {}),
        }),
      ),
    );
  };

  const updateEventResult = async (
    eventId: string,
    input: UpdateCalendarEventInput,
  ): Promise<CalendarEventWriteResult> => {
    const { recurrence, revision, ...rest } = input;
    return unwrapEventWrite(
      await request<unknown>(
        `${basePath}/events/${encodeURIComponent(eventId)}`,
        send("PATCH", {
          ...rest,
          expected_revision: revision,
          ...(recurrence !== undefined ? { recurrence_json: recurrence } : {}),
        }),
      ),
    );
  };

  return {
    getSettings: async (): Promise<CalendarSettingsRecord> =>
      settingsOf(await request<unknown>(`${basePath}/settings`)),

    /** The server replaces the whole record, so send every setting. */
    updateSettings: async (input: UpdateCalendarSettingsInput): Promise<CalendarSettingsRecord> =>
      settingsOf(await request<unknown>(`${basePath}/settings`, send("PUT", input))),

    readRange: async (params: {
      from: string;
      to: string;
      includeSuggestions?: boolean;
    }): Promise<CalendarRangeResponse> => {
      const res = wireOf(
        await request<unknown>(
          `${basePath}/range${buildQuery({
            from: params.from,
            to: params.to,
            include_suggestions: params.includeSuggestions,
          })}`,
        ),
      );
      return {
        server_time: wireMaybe(res.server_time) ?? undefined,
        settings: settingsOf(res.settings),
        events: wireList(res.events).map(calendarEventOf),
        suggestions: wireList(res.suggestions).map(calendarChangeOf),
        shortfalls: shortfallsOf(res.shortfalls),
        assigned_tasks: wireList(res.assigned_tasks),
      };
    },

    availability: (params: {
      from: string;
      to: string;
      minMinutes?: number;
    }): Promise<CalendarAvailabilityResponse> =>
      request<CalendarAvailabilityResponse>(
        `${basePath}/availability${buildQuery({
          from: params.from,
          to: params.to,
          min_minutes: params.minMinutes,
        })}`,
      ),

    createEventResult,

    createEvent: async (input: CreateCalendarEventInput): Promise<CalendarEventRecord> =>
      (await createEventResult(input)).event,

    updateEventResult,

    updateEvent: async (
      eventId: string,
      input: UpdateCalendarEventInput,
    ): Promise<CalendarEventRecord> => (await updateEventResult(eventId, input)).event,

    trashEvent: async (eventId: string): Promise<void> => {
      await request<unknown>(
        `${basePath}/events/${encodeURIComponent(eventId)}/trash`,
        send("POST", {}),
      );
    },

    restoreEvent: async (eventId: string): Promise<CalendarEventRecord> =>
      unwrapEventWrite(
        await request<unknown>(
          `${basePath}/events/${encodeURIComponent(eventId)}/restore`,
          send("POST", {}),
        ),
      ).event,

    applyChange: (input: {
      note?: string;
      items: CalendarChangeItemInput[];
      requestId?: string;
    }): Promise<CalendarChangeRecord> =>
      request<CalendarChangeRecord>(
        `${basePath}/changes`,
        send(
          "POST",
          {
            items: input.items.map(serializeChangeItem),
            ...(input.note !== undefined ? { note: input.note } : {}),
          },
          input.requestId ? { "Idempotency-Key": input.requestId } : undefined,
        ),
      ),

    listChanges: async (params?: {
      state?: CalendarChangeRecord["state"];
      limit?: number;
    }): Promise<CalendarChangeRecord[]> => {
      const res = await request<{ changes?: unknown[] }>(
        `${basePath}/changes${buildQuery({ state: params?.state, limit: params?.limit })}`,
      );
      return (res.changes ?? []).map(calendarChangeOf);
    },

    acceptSuggestion: async (changeId: string): Promise<CalendarChangeRecord> =>
      calendarChangeOf(
        await request<unknown>(
          `${basePath}/changes/${encodeURIComponent(changeId)}/accept`,
          send("POST", {}),
        ),
      ),

    declineSuggestion: async (changeId: string): Promise<CalendarChangeRecord> =>
      calendarChangeOf(
        await request<unknown>(
          `${basePath}/changes/${encodeURIComponent(changeId)}/decline`,
          send("POST", {}),
        ),
      ),

    /** Puts the items back, except the ones the owner or a website changed since. */
    undoChange: async (changeId: string): Promise<CalendarUndoResult> => {
      const res = wireOf(
        await request<unknown>(
          `${basePath}/changes/${encodeURIComponent(changeId)}/undo`,
          send("POST", {}),
        ),
      );
      return { change: calendarChangeOf(res.change ?? res), skipped: wireList(res.skipped) };
    },
  };
}

export type CalendarApi = ReturnType<typeof createCalendarApi>;
