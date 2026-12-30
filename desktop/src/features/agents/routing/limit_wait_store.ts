import { createDeviceSetting } from "@/shared/lib/device_setting";

export const MINUTE_MS = 60 * 1000;
export const HOUR_MS = 60 * MINUTE_MS;
export const DAY_MS = 24 * HOUR_MS;

/** Shortest manual wait schedule (1 minute). */
export const MIN_LIMIT_WAIT_MS = MINUTE_MS;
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
  account: string;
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

function cleanString(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function normalizeWait(raw: unknown): PersistedLimitWait | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const item = raw as Record<string, unknown>;
  const id = cleanString(item.id).trim();
  const conversationId = cleanString(item.conversationId).trim();
  const prompt = cleanString(item.prompt).trim();
  const engine = cleanString(item.engine).trim();
  const createdAtMs =
    typeof item.createdAtMs === "number" && Number.isFinite(item.createdAtMs)
      ? item.createdAtMs
      : Date.now();
  const resetAtMs =
    typeof item.resetAtMs === "number" && Number.isFinite(item.resetAtMs) ? item.resetAtMs : 0;
  if (!id || !conversationId || !prompt || !engine || resetAtMs <= 0) return undefined;
  const clampedReset = Math.min(resetAtMs, createdAtMs + MAX_LIMIT_WAIT_MS);
  return {
    id,
    conversationId,
    account: cleanString(item.account),
    prompt,
    engine,
    engineLabel: cleanString(item.engineLabel) || engine,
    model: cleanString(item.model),
    effort: cleanString(item.effort),
    profileId:
      typeof item.profileId === "string" && item.profileId.trim() ? item.profileId.trim() : null,
    profileLabel: cleanString(item.profileLabel) || "Local sign-in",
    hostId: cleanString(item.hostId) || "local",
    failedRunId:
      typeof item.failedRunId === "string" && item.failedRunId.trim()
        ? item.failedRunId.trim()
        : undefined,
    reason: cleanString(item.reason) || "Usage limit reached",
    createdAtMs,
    resetAtMs: clampedReset,
  };
}

function normalizeStore(raw: unknown): LimitWaitStoreData {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return DEFAULT_LIMIT_WAITS;
  const source = raw as Record<string, unknown>;
  const waits: Record<string, PersistedLimitWait> = {};
  if (source.waits && typeof source.waits === "object" && !Array.isArray(source.waits)) {
    const entries = Object.entries(source.waits as Record<string, unknown>).slice(
      -MAX_WAIT_ENTRIES,
    );
    for (const [key, value] of entries) {
      const normalized = normalizeWait(value);
      if (normalized) waits[key] = normalized;
    }
  }
  const waitHere: Record<string, boolean> = {};
  if (source.waitHere && typeof source.waitHere === "object" && !Array.isArray(source.waitHere)) {
    const entries = Object.entries(source.waitHere as Record<string, unknown>).slice(
      -MAX_WAIT_HERE_ENTRIES,
    );
    for (const [key, value] of entries) {
      if (typeof key === "string" && key.trim() && value === true) {
        waitHere[key] = true;
      }
    }
  }
  return { version: 1, waits, waitHere };
}

export const useLimitWaitSetting = createDeviceSetting<LimitWaitStoreData>({
  scope: "shell.limit-waits.v1",
  defaults: DEFAULT_LIMIT_WAITS,
  normalize: normalizeStore,
});

function makeWaitId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `wait-${crypto.randomUUID()}`;
  }
  return `wait-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
}

export function clampWaitDurationMs(ms: number): number {
  if (!Number.isFinite(ms) || ms <= 0) return DEFAULT_MAX_LIMIT_WAIT_MS;
  return Math.max(MIN_AUTO_WAIT_CAP_MS, Math.min(MAX_LIMIT_WAIT_MS, Math.round(ms)));
}

export function useLimitWait(conversationId: string | undefined): PersistedLimitWait | undefined {
  return useLimitWaitSetting((state) =>
    conversationId ? state.value.waits[conversationId] : undefined,
  );
}

export function useAllLimitWaits(): PersistedLimitWait[] {
  const waits = useLimitWaitSetting((state) => state.value.waits);
  return Object.values(waits).sort((a, b) => a.resetAtMs - b.resetAtMs);
}

export function useWaitItOutHere(conversationId: string | undefined): boolean {
  return useLimitWaitSetting((state) =>
    conversationId ? state.value.waitHere[conversationId] === true : false,
  );
}

export function getLimitWait(conversationId: string): PersistedLimitWait | undefined {
  return useLimitWaitSetting.getState().value.waits[conversationId];
}

export function isWaitItOutHere(conversationId: string): boolean {
  return useLimitWaitSetting.getState().value.waitHere[conversationId] === true;
}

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
  input: Omit<PersistedLimitWait, "id" | "createdAtMs"> & { createdAtMs?: number },
): PersistedLimitWait {
  const now = input.createdAtMs ?? Date.now();
  const minResetAt = now + 5_000;
  const maxResetAt = now + MAX_LIMIT_WAIT_MS;
  const clampedResetAt = Math.max(minResetAt, Math.min(maxResetAt, Math.round(input.resetAtMs)));
  const entry: PersistedLimitWait = {
    ...input,
    id: makeWaitId(),
    createdAtMs: now,
    resetAtMs: clampedResetAt,
    hostId: input.hostId || "local",
    profileLabel: input.profileLabel || "Local sign-in",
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

export function cancelLimitWait(conversationId: string): PersistedLimitWait | undefined {
  if (!conversationId) return undefined;
  const existing = useLimitWaitSetting.getState().value.waits[conversationId];
  if (!existing) return undefined;
  useLimitWaitSetting.getState().set((current) => {
    if (!current.waits[conversationId]) return current;
    const nextWaits = { ...current.waits };
    delete nextWaits[conversationId];
    return { ...current, waits: nextWaits };
  });
  return existing;
}

/**
 * Atomically claims and removes a persisted wait before dispatching its held prompt so duplicate
 * timers or sibling windows cannot send the same prompt twice.
 */
export function consumeLimitWait(
  conversationId: string,
  expectedId?: string,
): PersistedLimitWait | undefined {
  if (!conversationId) return undefined;
  const existing = useLimitWaitSetting.getState().value.waits[conversationId];
  if (!existing) return undefined;
  if (expectedId && existing.id !== expectedId) return undefined;
  useLimitWaitSetting.getState().set((current) => {
    const stored = current.waits[conversationId];
    if (!stored || (expectedId && stored.id !== expectedId)) return current;
    const nextWaits = { ...current.waits };
    delete nextWaits[conversationId];
    return { ...current, waits: nextWaits };
  });
  return existing;
}

export function formatWaitCapLabel(ms: number): string {
  const exact = AUTO_WAIT_CAP_OPTIONS.find((item) => item.ms === ms);
  if (exact) return exact.label;
  if (ms >= DAY_MS) {
    const days = Math.round(ms / DAY_MS);
    return days === 1 ? "1 day" : `${days} days`;
  }
  if (ms >= HOUR_MS) {
    const hours = Math.round(ms / HOUR_MS);
    return hours === 1 ? "1 hour" : `${hours} hours`;
  }
  const minutes = Math.max(1, Math.round(ms / MINUTE_MS));
  return minutes === 1 ? "1 minute" : `${minutes} minutes`;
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
