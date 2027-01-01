import { createDeviceSetting } from "@shared/lib/deviceSetting";

export const MINUTE_MS = 60 * 1000;
export const HOUR_MS = 60 * MINUTE_MS;
export const DAY_MS = 24 * HOUR_MS;
/** Shortest configurable automatic wait cap in Settings (1 hour). */
export const MIN_AUTO_WAIT_CAP_MS = HOUR_MS;
/** Default maximum wait for automatic recovery (6 hours). */
export const DEFAULT_MAX_LIMIT_WAIT_MS = 6 * HOUR_MS;
/** Maximum supported wait for a usage limit to reset (7 days). */
export const MAX_LIMIT_WAIT_MS = 7 * DAY_MS;

export interface WaitDurationOption {
  ms: number;
  label: string;
}

/** Configurable automatic wait-cap options (1 hour through 7 days). */
export const AUTO_WAIT_CAP_OPTIONS: readonly WaitDurationOption[] = [
  { ms: 1 * HOUR_MS, label: "1 hour" },
  { ms: 3 * HOUR_MS, label: "3 hours" },
  { ms: 6 * HOUR_MS, label: "6 hours" },
  { ms: 12 * HOUR_MS, label: "12 hours" },
  { ms: 1 * DAY_MS, label: "1 day" },
  { ms: 3 * DAY_MS, label: "3 days" },
  { ms: 7 * DAY_MS, label: "7 days" },
];

/** Quick wait durations offered when a provider does not report a reset timestamp. */
export const MANUAL_WAIT_PRESETS: readonly WaitDurationOption[] = [
  { ms: 15 * MINUTE_MS, label: "15 minutes" },
  { ms: 30 * MINUTE_MS, label: "30 minutes" },
  { ms: 1 * HOUR_MS, label: "1 hour" },
  { ms: 3 * HOUR_MS, label: "3 hours" },
  { ms: 6 * HOUR_MS, label: "6 hours" },
  { ms: 1 * DAY_MS, label: "1 day" },
  { ms: 3 * DAY_MS, label: "3 days" },
  { ms: 7 * DAY_MS, label: "7 days" },
];

export interface PersistedLimitWait {
  id: string;
  conversationId: string;
  /** Prompt held to be dispatched once `Date.now() >= resetAtMs`. */
  prompt: string;
  /** Engine/model/profile parked on for this wait. */
  engine: string;
  engineLabel: string;
  model: string;
  effort: string;
  profileId: string | null;
  profileLabel: string;
  /** Target execution host ("local" or remote host ID). Never falls back to another computer. */
  hostId: string;
  /** Failed run ID that created this wait, if known. */
  failedRunId?: string;
  /** Human-readable reason shown in the waiting banner. */
  reason: string;
  createdAtMs: number;
  /** Epoch milliseconds when the held prompt should resume (capped at 7 days from creation). */
  resetAtMs: number;
}

export interface LimitWaitStoreData {
  version: 1;
  waits: Record<string, PersistedLimitWait>;
  waitHere: Record<string, boolean>;
}

const MAX_WAIT_ENTRIES = 120;
const MAX_WAIT_HERE_ENTRIES = 400;

const DEFAULT_LIMIT_WAITS: LimitWaitStoreData = {
  version: 1,
  waits: {},
  waitHere: {},
};

const recordOf = (raw: unknown): Record<string, unknown> =>
  raw && typeof raw === "object" && !Array.isArray(raw) ? (raw as Record<string, unknown>) : {};
const textOf = (value: unknown): string => (typeof value === "string" ? value : "");
const trimmed = (value: unknown): string => textOf(value).trim();
const isNumber = (value: unknown): value is number =>
  typeof value === "number" && Number.isFinite(value);

function normalizeWait(raw: unknown): PersistedLimitWait | undefined {
  const item = recordOf(raw);
  const id = trimmed(item.id);
  const conversationId = trimmed(item.conversationId);
  const prompt = trimmed(item.prompt);
  const engine = trimmed(item.engine);
  const createdAtMs = isNumber(item.createdAtMs) ? item.createdAtMs : Date.now();
  const resetAtMs = isNumber(item.resetAtMs) ? item.resetAtMs : 0;
  if (!id || !conversationId || !prompt || !engine || resetAtMs <= 0) return undefined;
  return {
    id,
    conversationId,
    prompt,
    engine,
    engineLabel: textOf(item.engineLabel) || engine,
    model: textOf(item.model),
    effort: textOf(item.effort),
    profileId: trimmed(item.profileId) || null,
    profileLabel: textOf(item.profileLabel) || "Local sign-in",
    hostId: textOf(item.hostId) || "local",
    failedRunId: trimmed(item.failedRunId) || undefined,
    reason: textOf(item.reason) || "Usage limit reached",
    createdAtMs,
    resetAtMs: Math.min(resetAtMs, createdAtMs + MAX_LIMIT_WAIT_MS),
  };
}

function normalizeStore(raw: unknown): LimitWaitStoreData {
  const source = recordOf(raw);
  const waits: Record<string, PersistedLimitWait> = {};
  for (const [key, value] of Object.entries(recordOf(source.waits)).slice(-MAX_WAIT_ENTRIES)) {
    const wait = normalizeWait(value);
    if (wait) waits[key] = wait;
  }
  const waitHere = Object.fromEntries(
    Object.entries(recordOf(source.waitHere))
      .slice(-MAX_WAIT_HERE_ENTRIES)
      .filter(([key, value]) => key.trim() && value === true),
  ) as Record<string, boolean>;
  return { version: 1, waits, waitHere };
}

const useLimitWaitSetting = createDeviceSetting<LimitWaitStoreData>({
  scope: "shell.limit-waits.v1",
  defaults: DEFAULT_LIMIT_WAITS,
  normalize: normalizeStore,
});

export function clampWaitDurationMs(ms: number): number {
  if (!Number.isFinite(ms) || ms <= 0) return DEFAULT_MAX_LIMIT_WAIT_MS;
  return Math.max(MIN_AUTO_WAIT_CAP_MS, Math.min(MAX_LIMIT_WAIT_MS, Math.round(ms)));
}

export const useLimitWait = (conversationId: string): PersistedLimitWait | undefined =>
  useLimitWaitSetting((state) => state.value.waits[conversationId]);

export const useWaitItOutHere = (conversationId: string): boolean =>
  useLimitWaitSetting((state) => state.value.waitHere[conversationId] === true);

export function setWaitItOutHere(conversationId: string, enabled: boolean): void {
  if (!conversationId) return;
  useLimitWaitSetting.getState().set((current) => {
    const nextWaitHere = { ...current.waitHere };
    if (enabled) nextWaitHere[conversationId] = true;
    else delete nextWaitHere[conversationId];
    return { ...current, waitHere: nextWaitHere };
  });
}

export function scheduleLimitWait(
  input: Omit<PersistedLimitWait, "id" | "createdAtMs">,
): PersistedLimitWait {
  const now = Date.now();
  const minResetAt = now + 5_000;
  const maxResetAt = now + MAX_LIMIT_WAIT_MS;
  const clampedResetAt = Math.max(minResetAt, Math.min(maxResetAt, Math.round(input.resetAtMs)));
  const entry: PersistedLimitWait = {
    ...input,
    id: `wait-${crypto.randomUUID()}`,
    createdAtMs: now,
    resetAtMs: clampedResetAt,
    reason: input.reason || "Usage limit reached",
  };
  useLimitWaitSetting.getState().set((current) => {
    const entries = Object.entries(current.waits).filter(([key]) => key !== input.conversationId);
    entries.push([input.conversationId, entry]);
    return {
      ...current,
      waits: Object.fromEntries(entries.slice(-MAX_WAIT_ENTRIES)),
    };
  });
  return entry;
}

/**
 * Takes a chat's wait out, all of it or none. Whoever gets it back is the only one who may send its
 * prompt, so two timers or two windows can't send it twice. With `expectedId`, only that wait.
 */
export function takeLimitWait(
  conversationId: string,
  expectedId?: string,
): PersistedLimitWait | undefined {
  const existing = useLimitWaitSetting.getState().value.waits[conversationId];
  if (!existing || (expectedId && existing.id !== expectedId)) return undefined;
  useLimitWaitSetting.getState().set((current) => {
    const { [conversationId]: stored, ...waits } = current.waits;
    if (!stored || (expectedId && stored.id !== expectedId)) return current;
    return { ...current, waits };
  });
  return existing;
}

export function formatWaitCapLabel(ms: number): string {
  const exact = AUTO_WAIT_CAP_OPTIONS.find((item) => item.ms === ms);
  if (exact) return exact.label;
  const counted = (count: number, unit: string) => `${count} ${unit}${count === 1 ? "" : "s"}`;
  if (ms >= DAY_MS) return counted(Math.round(ms / DAY_MS), "day");
  if (ms >= HOUR_MS) return counted(Math.round(ms / HOUR_MS), "hour");
  return counted(Math.max(1, Math.round(ms / MINUTE_MS)), "minute");
}

export function formatCountdownDuration(ms: number): string {
  const clamped = Math.max(0, ms);
  if (clamped < 60_000) {
    const seconds = Math.max(1, Math.ceil(clamped / 1000));
    return `${seconds}s`;
  }
  const totalMinutes = Math.ceil(clamped / MINUTE_MS);
  if (totalMinutes < 60) {
    return `${totalMinutes}m`;
  }
  const totalHours = Math.floor(totalMinutes / 60);
  const remMinutes = totalMinutes % 60;
  if (totalHours < 24) {
    return remMinutes > 0 ? `${totalHours}h ${remMinutes}m` : `${totalHours}h`;
  }
  const days = Math.floor(totalHours / 24);
  const remHours = totalHours % 24;
  return remHours > 0 ? `${days}d ${remHours}h` : `${days}d`;
}

const clockFormat = new Intl.DateTimeFormat(undefined, {
  hour: "numeric",
  minute: "2-digit",
});

const weekdayClockFormat = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  hour: "numeric",
  minute: "2-digit",
});

const dateClockFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function formatResetClockTime(resetAtMs: number, now = Date.now()): string {
  const target = new Date(resetAtMs);
  if (Number.isNaN(target.getTime())) return "soon";
  const current = new Date(now);
  const sameDay =
    target.getFullYear() === current.getFullYear() &&
    target.getMonth() === current.getMonth() &&
    target.getDate() === current.getDate();
  if (sameDay) return clockFormat.format(target);

  const tomorrow = new Date(current);
  tomorrow.setDate(current.getDate() + 1);
  const isTomorrow =
    target.getFullYear() === tomorrow.getFullYear() &&
    target.getMonth() === tomorrow.getMonth() &&
    target.getDate() === tomorrow.getDate();
  if (isTomorrow) return `tomorrow at ${clockFormat.format(target)}`;

  const diffDays = (resetAtMs - now) / DAY_MS;
  if (diffDays <= 6.5) return weekdayClockFormat.format(target);
  return dateClockFormat.format(target);
}

/**
 * Extracts a future reset timestamp (in epoch ms, within 7 days) from free-form provider limit
 * error messages when structured `resetAtMs` metadata is absent.
 */
export function parseResetAtFromFailure(text: string | undefined, now = Date.now()): number | null {
  if (!text) return null;
  const trimmed = text.trim();
  if (!trimmed) return null;

  // 1. ISO-8601 timestamp (e.g. "resets at 2026-12-30T15:00:00Z")
  const isoMatch =
    /\b(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2})?(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2}))\b/.exec(trimmed);
  if (isoMatch?.[1]) {
    const parsed = Date.parse(isoMatch[1]);
    if (Number.isFinite(parsed) && parsed > now && parsed - now <= MAX_LIMIT_WAIT_MS + MINUTE_MS) {
      return Math.min(parsed, now + MAX_LIMIT_WAIT_MS);
    }
  }

  // 2. Relative duration (e.g. "resets in 2h 15m", "try again in 45 minutes", "retry after 90s", "in 3 days")
  const relMatch =
    /\b(?:resets?\s+in|try\s+again\s+in|retry\s+(?:after|in)|wait(?:\s+for)?|available\s+in|back\s+in)\s+(?:about\s+)?((?:\d+\s*(?:d(?:ays?)?|h(?:ours?|rs?)?|m(?:in(?:ute)?s?)?|s(?:ec(?:ond)?s?)?)\s*,?\s*(?:and\s+)?){1,3})/i.exec(
      trimmed,
    );
  if (relMatch?.[1]) {
    let deltaMs = 0;
    const partRegex =
      /(\d+)\s*(d(?:ays?)?|h(?:ours?|rs?)?|m(?:in(?:ute)?s?)?|s(?:ec(?:ond)?s?)?)/gi;
    let part: RegExpExecArray | null;
    while ((part = partRegex.exec(relMatch[1])) !== null) {
      const count = Number(part[1]);
      const unit = part[2]?.toLowerCase() ?? "";
      if (!Number.isFinite(count) || count <= 0) continue;
      if (unit.startsWith("d")) deltaMs += count * DAY_MS;
      else if (unit.startsWith("h")) deltaMs += count * HOUR_MS;
      else if (unit.startsWith("m")) deltaMs += count * MINUTE_MS;
      else if (unit.startsWith("s")) deltaMs += count * 1000;
    }
    if (deltaMs >= 5_000 && deltaMs <= MAX_LIMIT_WAIT_MS) {
      return now + deltaMs;
    }
  }

  // 3. Local clock time (e.g. "resets at 3:00 PM", "resets 4pm", "try again at 14:30")
  const clockMatch =
    /\b(?:resets?(?:\s+at)?|available\s+at|try\s+again\s+at|until)\s+(\d{1,2})(?::(\d{2}))?\s*(am|pm)?\b/i.exec(
      trimmed,
    );
  if (clockMatch?.[1]) {
    let hour = Number(clockMatch[1]);
    const minute = clockMatch[2] ? Number(clockMatch[2]) : 0;
    const meridiem = clockMatch[3]?.toLowerCase();
    if (
      Number.isFinite(hour) &&
      Number.isFinite(minute) &&
      minute >= 0 &&
      minute < 60 &&
      (meridiem ? hour >= 1 && hour <= 12 : hour >= 0 && hour <= 23)
    ) {
      if (meridiem === "pm" && hour < 12) hour += 12;
      if (meridiem === "am" && hour === 12) hour = 0;
      const candidate = new Date(now);
      candidate.setHours(hour, minute, 0, 0);
      if (candidate.getTime() <= now + 5_000) {
        candidate.setDate(candidate.getDate() + 1);
      }
      const result = candidate.getTime();
      if (result > now && result - now <= MAX_LIMIT_WAIT_MS) {
        return result;
      }
    }
  }

  return null;
}
