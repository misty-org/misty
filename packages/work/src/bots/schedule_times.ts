/** Legacy picker frequency used by compact schedule sheets. */
export type ScheduleEvery = "hour" | "day" | "weekdays" | "week";

export interface ScheduleTime {
  every: ScheduleEvery;
  hour: number;
  minute: number;
  /** For `week`: 0 is Sunday. */
  day: number;
}

/** Full M9 friendly UI schedule representation supporting every N min/hr, daily, weekdays, day of month, or raw cron. */
export type FriendlySchedule =
  | { kind: "every_minutes"; interval: number }
  | { kind: "every_hours"; interval: number; minute: number }
  | { kind: "daily"; hour: number; minute: number }
  | { kind: "weekdays"; days: number[]; hour: number; minute: number }
  | { kind: "month_day"; dayOfMonth: number; hour: number; minute: number }
  | { kind: "raw"; cron: string };

export interface ParsedCron {
  normalized: string;
  minutes: number[];
  hours: number[];
  daysOfMonth: number[];
  months: number[];
  daysOfWeek: number[];
  domRestricted: boolean;
  dowRestricted: boolean;
}

export type CronValidationResult =
  { valid: true; normalized: string; parsed: ParsedCron } | { valid: false; error: string };

export const WEEK_DAYS = [
  "Sunday",
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
] as const;

const SHORT_WEEK_DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] as const;

const MONTH_ALIASES: Readonly<Record<string, number>> = {
  jan: 1,
  feb: 2,
  mar: 3,
  apr: 4,
  may: 5,
  jun: 6,
  jul: 7,
  aug: 8,
  sep: 9,
  oct: 10,
  nov: 11,
  dec: 12,
};

const DOW_ALIASES: Readonly<Record<string, number>> = {
  sun: 0,
  mon: 1,
  tue: 2,
  wed: 3,
  thu: 4,
  fri: 5,
  sat: 6,
};

const MAX_DAYS_IN_MONTH: Readonly<Record<number, number>> = {
  1: 31,
  2: 29,
  3: 31,
  4: 30,
  5: 31,
  6: 30,
  7: 31,
  8: 31,
  9: 30,
  10: 31,
  11: 30,
  12: 31,
};

const CRON_MACROS: Readonly<Record<string, string>> = {
  "@hourly": "0 * * * *",
  "@daily": "0 0 * * *",
  "@midnight": "0 0 * * *",
  "@weekly": "0 0 * * 0",
  "@monthly": "0 0 1 * *",
};

/** Normalizes `@hourly`, `@daily`, `@midnight`, `@weekly`, and `@monthly` macros and collapses whitespace. */
export function normalizeCron(expr: string): string {
  const trimmed = expr.trim();
  const macro = CRON_MACROS[trimmed.toLowerCase()];
  if (macro) return macro;
  return trimmed.replace(/\s+/g, " ");
}

function parseAtom(
  token: string,
  min: number,
  max: number,
  aliases?: Readonly<Record<string, number>>,
): number | null {
  const lower = token.toLowerCase();
  if (aliases && Object.prototype.hasOwnProperty.call(aliases, lower)) {
    return aliases[lower]!;
  }
  if (!/^\d+$/.test(token)) return null;
  const num = Number(token);
  if (!Number.isInteger(num) || num < min || num > max) return null;
  return num;
}

function parseCronField(
  raw: string,
  min: number,
  max: number,
  options: { aliases?: Readonly<Record<string, number>>; wrapSevenToZero?: boolean } = {},
): { ok: true; values: number[]; wildcard: boolean } | { ok: false; error: string } {
  const trimmed = raw.trim();
  if (!trimmed) return { ok: false, error: "Cron field cannot be empty." };
  if (trimmed === "*") {
    const values: number[] = [];
    const upper = options.wrapSevenToZero ? 6 : max;
    for (let v = min; v <= upper; v++) values.push(v);
    return { ok: true, values, wildcard: true };
  }

  const set = new Set<number>();
  const segments = trimmed.split(",");
  for (const segment of segments) {
    if (!segment) return { ok: false, error: `Invalid empty list entry in "${raw}".` };
    const slashParts = segment.split("/");
    if (slashParts.length > 2) return { ok: false, error: `Invalid step expression "${segment}".` };

    const rangePart = slashParts[0]!;
    let step = 1;
    if (slashParts.length === 2) {
      const stepToken = slashParts[1]!;
      if (!/^\d+$/.test(stepToken)) return { ok: false, error: `Invalid step "${stepToken}".` };
      step = Number(stepToken);
      if (step < 1) return { ok: false, error: `Step must be >= 1 in "${segment}".` };
    }

    let start: number;
    let end: number;
    if (rangePart === "*") {
      start = min;
      end = options.wrapSevenToZero ? 6 : max;
    } else if (rangePart.includes("-")) {
      const bounds = rangePart.split("-");
      if (bounds.length !== 2) return { ok: false, error: `Invalid range "${rangePart}".` };
      const parsedStart = parseAtom(bounds[0]!, min, max, options.aliases);
      const parsedEnd = parseAtom(bounds[1]!, min, max, options.aliases);
      if (parsedStart === null || parsedEnd === null) {
        return { ok: false, error: `Value out of range in "${rangePart}".` };
      }
      if (parsedStart > parsedEnd) {
        return { ok: false, error: `Range start exceeds end in "${rangePart}".` };
      }
      start = parsedStart;
      end = parsedEnd;
    } else {
      const parsed = parseAtom(rangePart, min, max, options.aliases);
      if (parsed === null) {
        return { ok: false, error: `Invalid value "${rangePart}" (expected ${min}-${max}).` };
      }
      start = parsed;
      end = slashParts.length === 2 ? (options.wrapSevenToZero ? 6 : max) : parsed;
    }

    for (let v = start; v <= end; v += step) {
      set.add(options.wrapSevenToZero && v === 7 ? 0 : v);
    }
  }

  if (set.size === 0) return { ok: false, error: `No valid values in "${raw}".` };
  return { ok: true, values: [...set].sort((a, b) => a - b), wildcard: false };
}

/** Validates a 5-field cron expression (or macro) and rejects impossible calendar dates (e.g. Feb 30/31, Apr 31). */
export function validateCron(expr: string): CronValidationResult {
  const normalized = normalizeCron(expr);
  if (!normalized) return { valid: false, error: "Schedule cannot be empty." };

  const parts = normalized.split(" ");
  if (parts.length !== 5) {
    return {
      valid: false,
      error:
        "Cron schedule must have exactly 5 fields (minute hour day-of-month month day-of-week).",
    };
  }

  const [rawMin, rawHour, rawDom, rawMonth, rawDow] = parts as [
    string,
    string,
    string,
    string,
    string,
  ];

  const minRes = parseCronField(rawMin, 0, 59);
  if (!minRes.ok) return { valid: false, error: `Minute field: ${minRes.error}` };

  const hourRes = parseCronField(rawHour, 0, 23);
  if (!hourRes.ok) return { valid: false, error: `Hour field: ${hourRes.error}` };

  const domRes = parseCronField(rawDom, 1, 31);
  if (!domRes.ok) return { valid: false, error: `Day-of-month field: ${domRes.error}` };

  const monthRes = parseCronField(rawMonth, 1, 12, { aliases: MONTH_ALIASES });
  if (!monthRes.ok) return { valid: false, error: `Month field: ${monthRes.error}` };

  const dowRes = parseCronField(rawDow, 0, 7, { aliases: DOW_ALIASES, wrapSevenToZero: true });
  if (!dowRes.ok) return { valid: false, error: `Day-of-week field: ${dowRes.error}` };

  const hasPossibleCalendarDate = monthRes.values.some((month) => {
    const maxDay = MAX_DAYS_IN_MONTH[month] ?? 31;
    return domRes.values.some((day) => day <= maxDay);
  });
  if (!hasPossibleCalendarDate) {
    return {
      valid: false,
      error: "Impossible date: none of the selected months contain the selected day of the month.",
    };
  }

  return {
    valid: true,
    normalized,
    parsed: {
      normalized,
      minutes: minRes.values,
      hours: hourRes.values,
      daysOfMonth: domRes.values,
      months: monthRes.values,
      daysOfWeek: dowRes.values,
      domRestricted: !domRes.wildcard,
      dowRestricted: !dowRes.wildcard,
    },
  };
}

export function cronFromFriendly(schedule: FriendlySchedule): string {
  switch (schedule.kind) {
    case "every_minutes": {
      const interval = Math.max(1, Math.min(59, Math.floor(schedule.interval)));
      return interval === 1 ? "* * * * *" : `*/${interval} * * * *`;
    }
    case "every_hours": {
      const interval = Math.max(1, Math.min(23, Math.floor(schedule.interval)));
      const minute = Math.max(0, Math.min(59, Math.floor(schedule.minute)));
      return interval === 1 ? `${minute} * * * *` : `${minute} */${interval} * * *`;
    }
    case "daily": {
      const hour = Math.max(0, Math.min(23, Math.floor(schedule.hour)));
      const minute = Math.max(0, Math.min(59, Math.floor(schedule.minute)));
      return `${minute} ${hour} * * *`;
    }
    case "weekdays": {
      const hour = Math.max(0, Math.min(23, Math.floor(schedule.hour)));
      const minute = Math.max(0, Math.min(59, Math.floor(schedule.minute)));
      const days = [...new Set(schedule.days.map((d) => ((Math.floor(d) % 7) + 7) % 7))].sort(
        (a, b) => a - b,
      );
      if (days.length === 0 || days.length === 7) return `${minute} ${hour} * * *`;
      const dow = days.join(",") === "1,2,3,4,5" ? "1-5" : days.join(",");
      return `${minute} ${hour} * * ${dow}`;
    }
    case "month_day": {
      const dayOfMonth = Math.max(1, Math.min(31, Math.floor(schedule.dayOfMonth)));
      const hour = Math.max(0, Math.min(23, Math.floor(schedule.hour)));
      const minute = Math.max(0, Math.min(59, Math.floor(schedule.minute)));
      return `${minute} ${hour} ${dayOfMonth} * *`;
    }
    case "raw":
      return normalizeCron(schedule.cron);
  }
}

export function friendlyFromCron(expr: string): FriendlySchedule {
  const checked = validateCron(expr);
  if (!checked.valid) return { kind: "raw", cron: expr.trim() };

  const { normalized, parsed } = checked;
  const [rawMin, rawHour, rawDom, rawMonth, rawDow] = normalized.split(" ") as [
    string,
    string,
    string,
    string,
    string,
  ];

  // Every N minutes: "* * * * *" or "*/N * * * *"
  if (rawHour === "*" && rawDom === "*" && rawMonth === "*" && rawDow === "*") {
    if (rawMin === "*") return { kind: "every_minutes", interval: 1 };
    const stepMatch = /^\*\/(\d+)$/.exec(rawMin);
    if (stepMatch) {
      const interval = Number(stepMatch[1]);
      if (interval >= 1 && interval <= 59) return { kind: "every_minutes", interval };
    }
  }

  // Every N hours: "M * * * *" or "M */N * * *"
  if (parsed.minutes.length === 1 && rawDom === "*" && rawMonth === "*" && rawDow === "*") {
    const minute = parsed.minutes[0]!;
    if (rawHour === "*") return { kind: "every_hours", interval: 1, minute };
    const hourStepMatch = /^\*\/(\d+)$/.exec(rawHour);
    if (hourStepMatch) {
      const interval = Number(hourStepMatch[1]);
      if (interval >= 1 && interval <= 23) return { kind: "every_hours", interval, minute };
    }
  }

  // Daily / chosen weekdays / day of month at a single hour:minute
  if (parsed.minutes.length === 1 && parsed.hours.length === 1 && rawMonth === "*") {
    const minute = parsed.minutes[0]!;
    const hour = parsed.hours[0]!;
    if (rawDom === "*" && rawDow === "*") {
      return { kind: "daily", hour, minute };
    }
    if (rawDom === "*" && parsed.dowRestricted) {
      if (parsed.daysOfWeek.length === 7) return { kind: "daily", hour, minute };
      return { kind: "weekdays", days: [...parsed.daysOfWeek], hour, minute };
    }
    if (parsed.domRestricted && parsed.daysOfMonth.length === 1 && rawDow === "*") {
      return { kind: "month_day", dayOfMonth: parsed.daysOfMonth[0]!, hour, minute };
    }
  }

  return { kind: "raw", cron: normalized };
}

export function cronOf({ every, hour, minute, day }: ScheduleTime): string {
  if (every === "hour") return `${minute} * * * *`;
  const days = every === "weekdays" ? "1-5" : every === "week" ? String(day) : "*";
  return `${minute} ${hour} * * ${days}`;
}

const numberIn = (text: string | undefined, most: number) => {
  const value = Number(text);
  return text && /^\d{1,2}$/.test(text) && value <= most ? value : undefined;
};

/** Legacy helper reading simple picker presets, or null for richer schedules. */
export function timeOfCron(cron: string): ScheduleTime | null {
  const [minutes, hours, monthDay, month, weekDay, ...rest] = normalizeCron(cron).split(" ");
  const minute = numberIn(minutes, 59);
  if (minute === undefined || monthDay !== "*" || month !== "*" || rest.length) return null;
  if (hours === "*") return weekDay === "*" ? { every: "hour", hour: 9, minute, day: 1 } : null;
  const hour = numberIn(hours, 23);
  if (hour === undefined) return null;
  if (weekDay === "*") return { every: "day", hour, minute, day: 1 };
  if (weekDay === "1-5") return { every: "weekdays", hour, minute, day: 1 };
  const day = numberIn(weekDay, 7);
  return day === undefined ? null : { every: "week", hour, minute, day: day % 7 };
}

const clock = (hour: number, minute: number) =>
  new Intl.DateTimeFormat("en-US", { hour: "numeric", minute: "2-digit" }).format(
    new Date(2024, 0, 1, hour, minute),
  );

/** Human-readable schedule description for all friendly schedules; raw cron falls back to itself. */
export function whenText(cron: string): string {
  const schedule = friendlyFromCron(cron);
  switch (schedule.kind) {
    case "every_minutes":
      return schedule.interval === 1 ? "Every minute" : `Every ${schedule.interval} minutes`;
    case "every_hours": {
      const base = schedule.interval === 1 ? "Every hour" : `Every ${schedule.interval} hours`;
      return schedule.minute ? `${base} at :${String(schedule.minute).padStart(2, "0")}` : base;
    }
    case "daily":
      return `Every day at ${clock(schedule.hour, schedule.minute)}`;
    case "weekdays": {
      const at = clock(schedule.hour, schedule.minute);
      if (schedule.days.join(",") === "1,2,3,4,5") return `Weekdays at ${at}`;
      if (schedule.days.length === 1) return `${WEEK_DAYS[schedule.days[0]!]}s at ${at}`;
      return `${schedule.days.map((d) => SHORT_WEEK_DAYS[d]).join(", ")} at ${at}`;
    }
    case "month_day":
      return `Day ${schedule.dayOfMonth} of every month at ${clock(schedule.hour, schedule.minute)}`;
    case "raw":
      return schedule.cron;
  }
}

interface LocalDateParts {
  year: number;
  month: number;
  day: number;
  weekday: number;
  hour: number;
  minute: number;
}

const formatterCache = new Map<string, Intl.DateTimeFormat>();

function getTzFormatter(timezone: string): Intl.DateTimeFormat {
  let formatter = formatterCache.get(timezone);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      weekday: "short",
      hour: "2-digit",
      minute: "2-digit",
      hourCycle: "h23",
    });
    formatterCache.set(timezone, formatter);
  }
  return formatter;
}

function getLocalParts(ms: number, formatter: Intl.DateTimeFormat): LocalDateParts {
  let year = 0;
  let month = 1;
  let day = 1;
  let weekday = 0;
  let hour = 0;
  let minute = 0;
  for (const part of formatter.formatToParts(new Date(ms))) {
    switch (part.type) {
      case "year":
        year = Number(part.value);
        break;
      case "month":
        month = Number(part.value);
        break;
      case "day":
        day = Number(part.value);
        break;
      case "weekday":
        weekday = DOW_ALIASES[part.value.slice(0, 3).toLowerCase()] ?? 0;
        break;
      case "hour": {
        const parsedHour = Number(part.value);
        hour = parsedHour === 24 ? 0 : parsedHour;
        break;
      }
      case "minute":
        minute = Number(part.value);
        break;
    }
  }
  return { year, month, day, weekday, hour, minute };
}

function daysInGregorianMonth(year: number, month: number): number {
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

function weekdayOfCivilDate(year: number, month: number, day: number): number {
  return new Date(Date.UTC(year, month - 1, day)).getUTCDay();
}

/** Converts a local wall-clock time in `timezone` to UTC ms, returning null if that local time is skipped by DST. */
function exactLocalToUtcMs(
  year: number,
  month: number,
  day: number,
  hour: number,
  minute: number,
  formatter: Intl.DateTimeFormat,
  minUtcMs: number,
): number | null {
  const naiveUtc = Date.UTC(year, month - 1, day, hour, minute, 0, 0);
  // Probe offsets around the naive timestamp to catch both standard time and DST fallback duplicates.
  const firstParts = getLocalParts(naiveUtc, formatter);
  const firstAsUtc = Date.UTC(
    firstParts.year,
    firstParts.month - 1,
    firstParts.day,
    firstParts.hour,
    firstParts.minute,
    0,
    0,
  );
  const offset1 = firstAsUtc - naiveUtc;
  const guess1 = naiveUtc - offset1;

  // Check guess1 and ±1 hour to cleanly resolve DST fall-back (choosing earliest instant > minUtcMs).
  const candidates = [guess1 - 3_600_000, guess1, guess1 + 3_600_000];
  const matches: number[] = [];
  for (const candidate of candidates) {
    const parts = getLocalParts(candidate, formatter);
    if (
      parts.year === year &&
      parts.month === month &&
      parts.day === day &&
      parts.hour === hour &&
      parts.minute === minute &&
      candidate >= minUtcMs
    ) {
      if (!matches.includes(candidate)) matches.push(candidate);
    }
  }
  if (matches.length === 0) return null;
  matches.sort((a, b) => a - b);
  return matches[0]!;
}

function nextInSorted(list: readonly number[], value: number): number | undefined {
  for (const item of list) {
    if (item >= value) return item;
  }
  return undefined;
}

/**
 * Computes the next `count` scheduled run timestamps for a cron expression in an IANA timezone.
 * Throws if the cron expression or timezone is invalid.
 */
export function nextScheduleRuns(
  expr: string,
  options: { count: number; timezone: string; from?: Date | string },
): Date[] {
  const checked = validateCron(expr);
  if (!checked.valid) {
    throw new Error(checked.error);
  }
  const count = Math.max(0, Math.floor(options.count));
  if (count === 0) return [];

  const formatter = getTzFormatter(options.timezone);
  const { parsed } = checked;

  const fromMs =
    options.from instanceof Date
      ? options.from.getTime()
      : typeof options.from === "string"
        ? Date.parse(options.from)
        : Date.now();
  if (!Number.isFinite(fromMs)) {
    throw new Error("Invalid start time for schedule preview.");
  }

  // Strictly after `from`, aligned to the next whole minute.
  const minUtcMs = Math.floor(fromMs / 60_000) * 60_000 + 60_000;
  const startLocal = getLocalParts(minUtcMs, formatter);

  let year = startLocal.year;
  let month = startLocal.month;
  let day = startLocal.day;
  let hour = startLocal.hour;
  let minute = startLocal.minute;

  const maxYear = startLocal.year + 8;
  const results: Date[] = [];

  const advanceDay = () => {
    day += 1;
    hour = 0;
    minute = 0;
    if (day > daysInGregorianMonth(year, month)) {
      day = 1;
      month += 1;
      if (month > 12) {
        month = 1;
        year += 1;
      }
    }
  };

  while (results.length < count && year <= maxYear) {
    // 1. Month match
    const nextMonth = nextInSorted(parsed.months, month);
    if (nextMonth === undefined) {
      year += 1;
      month = parsed.months[0]!;
      day = 1;
      hour = 0;
      minute = 0;
      continue;
    }
    if (nextMonth !== month) {
      month = nextMonth;
      day = 1;
      hour = 0;
      minute = 0;
      continue;
    }

    // 2. Day match (respecting standard cron DOM/DOW OR semantics when both are restricted)
    const maxDay = daysInGregorianMonth(year, month);
    if (day > maxDay) {
      day = 1;
      month += 1;
      if (month > 12) {
        month = 1;
        year += 1;
      }
      hour = 0;
      minute = 0;
      continue;
    }

    const domMatch = parsed.daysOfMonth.includes(day);
    const dowMatch = parsed.daysOfWeek.includes(weekdayOfCivilDate(year, month, day));
    const dayMatches =
      parsed.domRestricted && parsed.dowRestricted ? domMatch || dowMatch : domMatch && dowMatch;
    if (!dayMatches) {
      advanceDay();
      continue;
    }

    // 3. Hour match
    const nextHour = nextInSorted(parsed.hours, hour);
    if (nextHour === undefined) {
      advanceDay();
      continue;
    }
    if (nextHour !== hour) {
      hour = nextHour;
      minute = 0;
      continue;
    }

    // 4. Minute match
    const nextMin = nextInSorted(parsed.minutes, minute);
    if (nextMin === undefined) {
      hour += 1;
      minute = 0;
      if (hour > 23) advanceDay();
      continue;
    }
    minute = nextMin;

    // 5. Convert local wall clock to exact UTC instant (skipping DST spring-forward gaps)
    const minCandidate =
      results.length > 0 ? results[results.length - 1]!.getTime() + 60_000 : minUtcMs;
    const utcMs = exactLocalToUtcMs(year, month, day, hour, minute, formatter, minCandidate);
    if (utcMs !== null) {
      results.push(new Date(utcMs));
    }

    // Step forward by 1 minute for the next iteration.
    minute += 1;
    if (minute > 59) {
      minute = 0;
      hour += 1;
      if (hour > 23) advanceDay();
    }
  }

  return results;
}
