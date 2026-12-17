import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "./session";

// A single in-memory buffer for this desktop window. No paths, query strings,
// user text, headers, server errors or caller-provided IDs enter the snapshot.
export const requestTraceLimit = 200;
export interface RequestTrace {
  name: string;
  traceId: string;
  endedAt: number;
  durationMs: number;
  outcome: number | "Canceled" | "Network error" | "Invalid response";
}

type Context = { account: string; profile: string; spaceId: string | null };
const empty: readonly RequestTrace[] = [];
let traces = empty;
let key = "";
let epoch = 0;
let readContext: (() => Context) | undefined;
const listeners = new Set<() => void>();

function currentKey(scope: Context | undefined) {
  if (
    !scope?.account ||
    !scope.profile ||
    isAPISessionTransitioning() ||
    isAPISignedOut() ||
    readAPIAccountId() !== scope.account
  )
    return "";
  return JSON.stringify([scope.account, scope.profile, scope.spaceId, readAPISessionGeneration()]);
}

function update(rows: readonly RequestTrace[]) {
  traces = rows;
  for (const listener of listeners) listener();
}

export function clearRequestTraces() {
  epoch++;
  if (traces.length) update(empty);
}

export function followRequestTraces(read: () => Context) {
  readContext = read;
  const sync = () => {
    if (readContext !== read) return;
    const current = currentKey(read());
    if (key !== current) {
      key = current;
      clearRequestTraces();
    }
  };
  sync();
  return {
    sync,
    stop() {
      if (readContext !== read) return;
      readContext = undefined;
      key = "";
      clearRequestTraces();
    },
  };
}

export function subscribeToRequestTraces(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
export const requestTraceSnapshot = () =>
  key && key === currentKey(readContext?.()) ? traces : empty;

// Use fixed span names so arbitrary identifiers never appear as names. Skip
// unrelated Space traffic, cross-Space indexes, sign-in and token endpoints.
function operationFor(path: string, spaceId: string | null) {
  const parts = path.split(/[?#]/, 1)[0]!.split("/");
  if (
    parts[0] ||
    parts.some((part) => part === ".." || part === "." || /%2e|%2f|%5c|\\/i.test(part))
  )
    return;
  if (parts[1] === "spaces") {
    if (!spaceId || parts[2] !== encodeURIComponent(spaceId)) return;
    switch (parts[3]) {
      case "conversations":
        return parts[5] === "agent-threads" ? "Agent threads" : "Conversations";
      case "agent-threads":
        return "Agent threads";
      case "tasks":
        return "Tasks";
      case "projects":
        return "Projects";
      case "artifacts":
        return "Artifacts";
      case "nodes":
        return "Library";
      case "members":
        return "Members";
      case "roles":
        return "Roles";
      default:
        return "Space";
    }
  }
  if (spaceId !== null) return;
  switch (parts[1]) {
    case "agents":
      return "Agents";
    case "devices":
      return "Devices";
    case "apps":
      return "Apps";
    case "notifications":
      return "Notifications";
    default:
      return;
  }
}

export function beginRequestTrace(path: string, method: string, generatedId: string | null) {
  if (
    !readContext ||
    !generatedId ||
    !/^desktop_(?:[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}|[a-z0-9]{6,12}_[a-z0-9]{1,12})$/.test(
      generatedId,
    )
  )
    return;
  const context = readContext();
  const current = currentKey(context);
  if (!current) return;
  if (key !== current) {
    key = current;
    clearRequestTraces();
  }
  const operation = operationFor(path, context.spaceId);
  const verb = method.toUpperCase();
  if (!operation || !["GET", "HEAD", "PUT", "POST", "PATCH", "DELETE"].includes(verb)) return;
  const name = verb + " " + operation;
  const started = performance.now();
  const sequence = epoch;
  let recorded = false;
  return (outcome: RequestTrace["outcome"]) => {
    if (recorded || sequence !== epoch || current !== currentKey(readContext?.())) return;
    recorded = true;
    const entry = {
      name,
      traceId: generatedId,
      endedAt: Date.now(),
      durationMs: Math.max(0, Math.round(performance.now() - started)),
      outcome,
    };
    update([entry, ...traces.slice(0, requestTraceLimit - 1)]);
  };
}
