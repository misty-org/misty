// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong): upgrade-announcement.ts.
// See NOTICE.

const PENDING_KEY = "misty.updater.pendingReleaseNotes:v1";
const LAST_SEEN_KEY = "misty.updater.lastSeenVersion:v1";

export interface ReleaseNotes {
  version: string;
  date: string | null;
  notes: string;
}

function normalizeVersion(version: string): string {
  return version.trim().replace(/^v/i, "");
}

const sign = (diff: number) => (diff > 0 ? 1 : diff < 0 ? -1 : 0);

function compareIdentifiers(a: string, b: string): number {
  const numeric = /^\d+$/;
  if (numeric.test(a) && numeric.test(b)) return sign(Number(a) - Number(b));
  if (numeric.test(a)) return -1;
  if (numeric.test(b)) return 1;
  return sign(a.localeCompare(b));
}

export function compareVersions(a: string, b: string): number {
  const split = (version: string) => {
    const [core = "", pre] = normalizeVersion(version).split("+")[0].split(/-(.*)/s);
    return {
      core: core.split(".").map((part) => (/^\d+$/.test(part) ? Number(part) : Number.NaN)),
      pre: pre ? pre.split(".") : [],
    };
  };
  const left = split(a);
  const right = split(b);
  if (left.core.some(Number.isNaN) || right.core.some(Number.isNaN)) return 0;
  for (let i = 0; i < Math.max(left.core.length, right.core.length); i += 1) {
    const diff = sign((left.core[i] ?? 0) - (right.core[i] ?? 0));
    if (diff !== 0) return diff;
  }
  if (left.pre.length === 0 || right.pre.length === 0) {
    return sign(right.pre.length - left.pre.length);
  }
  for (let i = 0; i < Math.max(left.pre.length, right.pre.length); i += 1) {
    if (left.pre[i] === undefined) return -1;
    if (right.pre[i] === undefined) return 1;
    const diff = compareIdentifiers(left.pre[i], right.pre[i]);
    if (diff !== 0) return diff;
  }
  return 0;
}

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {}
}

export function rememberReleaseNotes(update: {
  version: string;
  date?: string | null;
  body?: string | null;
}) {
  const notes = update.body?.trim();
  if (!notes) {
    write(PENDING_KEY, null);
    return;
  }
  const pending: ReleaseNotes = {
    version: normalizeVersion(update.version),
    date: update.date ?? null,
    notes,
  };
  write(PENDING_KEY, JSON.stringify(pending));
}

function readPending(): ReleaseNotes | null {
  const raw = read(PENDING_KEY);
  if (!raw) return null;
  try {
    const value = JSON.parse(raw) as Partial<ReleaseNotes>;
    if (typeof value.version !== "string" || typeof value.notes !== "string") return null;
    return {
      version: value.version,
      date: typeof value.date === "string" ? value.date : null,
      notes: value.notes,
    };
  } catch {
    return null;
  }
}

export function takeReleaseNotes(current: string): ReleaseNotes | null {
  const version = normalizeVersion(current);
  if (!version) return null;
  const lastSeen = read(LAST_SEEN_KEY);
  write(LAST_SEEN_KEY, version);
  const pending = readPending();
  if (!pending) return null;
  const ahead = compareVersions(pending.version, version);
  if (ahead > 0) return null;
  write(PENDING_KEY, null);
  if (ahead < 0 || pending.version !== version) return null;
  if (lastSeen && compareVersions(version, lastSeen) <= 0) return null;
  return pending;
}
