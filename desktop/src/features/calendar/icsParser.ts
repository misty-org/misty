import type { CalendarRecurrence } from "@misty/core/calendar/calendarTypes";
import { wallTimeToIso } from "@misty/core/calendar/weekLayout";
import { createDeviceSetting } from "@shared/lib/deviceSetting";

export interface ParsedIcsEvent {
  uid: string;
  title: string;
  startAt: string;
  endAt: string;
  allDay: boolean;
  timezone?: string;
  recurrence?: CalendarRecurrence;
  location?: string;
  note?: string;
  link?: string;
}

export interface CalendarFeedSubscription {
  id: string;
  url: string;
  name: string;
  lastSyncedAt?: number;
  eventCount?: number;
}

export const useCalendarFeedsStore = createDeviceSetting<CalendarFeedSubscription[]>({
  scope: "calendar.ics-feeds.v1",
  defaults: [],
  normalize: (raw) => {
    if (!Array.isArray(raw)) return [];
    return raw
      .filter((item): item is CalendarFeedSubscription => {
        if (!item || typeof item !== "object") return false;
        const c = item as Partial<CalendarFeedSubscription>;
        return typeof c.id === "string" && typeof c.url === "string" && typeof c.name === "string";
      })
      .slice(0, 20);
  },
});

/** Unfolds RFC-5545 folded lines (`CRLF` or `LF` followed by space or tab). */
export function unfoldIcsLines(raw: string): string[] {
  return raw
    .replace(/\r\n[ \t]/g, "")
    .replace(/\n[ \t]/g, "")
    .split(/\r?\n/);
}

function unescapeIcsText(value: string): string {
  return value
    .replace(/\\n/gi, "\n")
    .replace(/\\,/g, ",")
    .replace(/\\;/g, ";")
    .replace(/\\\\/g, "\\");
}

function parseIcsDateTime(
  rawValue: string,
  params: Record<string, string>,
  fallbackTz: string,
): { iso: string; allDay: boolean; timezone?: string } | null {
  const val = rawValue.trim();
  const tz = params.TZID || fallbackTz;
  const dateOnly = /^(\d{4})(\d{2})(\d{2})$/.exec(val);
  if (dateOnly || params.VALUE === "DATE") {
    const m = /^(\d{4})(\d{2})(\d{2})/.exec(val);
    if (!m) return null;
    const day = `${m[1]}-${m[2]}-${m[3]}`;
    return { iso: `${day}T00:00:00.000Z`, allDay: true, timezone: tz };
  }
  const dt = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(Z?)$/.exec(val);
  if (!dt) return null;
  const [, y, mo, d, h, mi, s, z] = dt;
  if (z === "Z") {
    return { iso: `${y}-${mo}-${d}T${h}:${mi}:${s}.000Z`, allDay: false, timezone: "UTC" };
  }
  try {
    const iso = wallTimeToIso(`${y}-${mo}-${d}`, `${h}:${mi}`, tz);
    return { iso, allDay: false, timezone: tz };
  } catch {
    return { iso: `${y}-${mo}-${d}T${h}:${mi}:${s}.000Z`, allDay: false, timezone: tz };
  }
}

const FREQ_MAP: Record<string, CalendarRecurrence["freq"]> = {
  DAILY: "daily",
  WEEKLY: "weekly",
  MONTHLY: "monthly",
  YEARLY: "yearly",
};

const DAY_CODES = new Set(["MO", "TU", "WE", "TH", "FR", "SA", "SU"]);

/** Converts an RFC-5545 `RRULE` string into Misty's `CalendarRecurrence` shape. */
export function parseIcsRrule(raw: string, fallbackTz: string): CalendarRecurrence | undefined {
  const parts = new Map<string, string>();
  for (const segment of raw.trim().split(";")) {
    const eq = segment.indexOf("=");
    if (eq <= 0) continue;
    parts.set(segment.slice(0, eq).toUpperCase(), segment.slice(eq + 1).trim());
  }
  const freq = FREQ_MAP[(parts.get("FREQ") ?? "").toUpperCase()];
  if (!freq) return undefined;
  const out: CalendarRecurrence = { freq };
  const interval = Number(parts.get("INTERVAL"));
  if (Number.isInteger(interval) && interval > 1 && interval <= 99) {
    out.interval = interval;
  }
  const byDayRaw = parts.get("BYDAY");
  if (byDayRaw) {
    const days = byDayRaw
      .split(",")
      .map((d) =>
        d
          .trim()
          .replace(/^[-+]?\d+/, "")
          .toUpperCase(),
      )
      .filter((d) => DAY_CODES.has(d));
    if (days.length > 0) {
      (out as Record<string, unknown>).by_day = days;
    }
  }
  const count = Number(parts.get("COUNT"));
  if (Number.isInteger(count) && count > 0) {
    (out as Record<string, unknown>).count = count;
  }
  const untilRaw = parts.get("UNTIL");
  if (untilRaw) {
    const parsed = parseIcsDateTime(untilRaw, {}, fallbackTz);
    if (parsed) out.until = parsed.iso;
  }
  return out;
}

/** Parses an RFC-5545 `.ics` calendar text into Misty-ready events with recurrences & timezones. */
export function parseIcsText(rawText: string, defaultTimezone = "UTC"): ParsedIcsEvent[] {
  const lines = unfoldIcsLines(rawText);
  const events: ParsedIcsEvent[] = [];
  let inEvent = false;
  let current: Record<string, { value: string; params: Record<string, string> }> = {};
  let exdates: string[] = [];

  const flush = () => {
    const summary = current.SUMMARY?.value ? unescapeIcsText(current.SUMMARY.value).trim() : "";
    const startRaw = current.DTSTART;
    if (!summary || !startRaw) return;
    const start = parseIcsDateTime(startRaw.value, startRaw.params, defaultTimezone);
    if (!start) return;
    const endRaw = current.DTEND;
    let endIso = start.iso;
    if (endRaw) {
      const end = parseIcsDateTime(endRaw.value, endRaw.params, start.timezone ?? defaultTimezone);
      if (end) endIso = end.iso;
    } else if (!start.allDay) {
      endIso = new Date(Date.parse(start.iso) + 60 * 60 * 1000).toISOString();
    }
    const recurrence = current.RRULE?.value
      ? parseIcsRrule(current.RRULE.value, start.timezone ?? defaultTimezone)
      : undefined;
    if (recurrence && exdates.length > 0) {
      recurrence.skip = [...new Set(exdates)].sort();
    }
    const uid =
      current.UID?.value?.trim() || `ics-${events.length + 1}-${Date.parse(start.iso) || 0}`;
    const url = current.URL?.value?.trim();
    events.push({
      uid,
      title: summary.slice(0, 200),
      startAt: start.iso,
      endAt: endIso,
      allDay: start.allDay,
      timezone: start.timezone,
      recurrence,
      location: current.LOCATION?.value
        ? unescapeIcsText(current.LOCATION.value).trim()
        : undefined,
      note: current.DESCRIPTION?.value
        ? unescapeIcsText(current.DESCRIPTION.value).trim().slice(0, 4000)
        : undefined,
      link: url && /^https?:\/\//i.test(url) ? url : undefined,
    });
  };

  for (const line of lines) {
    const trimmed = line.trim();
    if (trimmed === "BEGIN:VEVENT") {
      inEvent = true;
      current = {};
      exdates = [];
      continue;
    }
    if (trimmed === "END:VEVENT") {
      if (inEvent) flush();
      inEvent = false;
      current = {};
      exdates = [];
      continue;
    }
    if (!inEvent) continue;
    const colon = line.indexOf(":");
    if (colon <= 0) continue;
    const head = line.slice(0, colon);
    const value = line.slice(colon + 1);
    const [rawName, ...paramParts] = head.split(";");
    const name = rawName!.trim().toUpperCase();
    const params: Record<string, string> = {};
    for (const part of paramParts) {
      const eq = part.indexOf("=");
      if (eq > 0) {
        params[part.slice(0, eq).trim().toUpperCase()] = part
          .slice(eq + 1)
          .trim()
          .replace(/^"|"$/g, "");
      }
    }
    if (name === "EXDATE") {
      for (const token of value.split(",")) {
        const parsed = parseIcsDateTime(token, params, defaultTimezone);
        if (parsed) exdates.push(parsed.iso.slice(0, 10));
      }
    } else {
      current[name] = { value, params };
    }
  }

  return events;
}
