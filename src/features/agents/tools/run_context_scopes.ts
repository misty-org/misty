import type { AiInvocationDeviceContext } from "@/features/agents/runs/invocations/invocation_types";
import type { RunDeviceContext, RunEntry } from "./run_contexts";
import { asContext, change } from "./run_contexts";

const browserOnly = (capabilities: unknown) =>
  Array.isArray(capabilities) &&
  capabilities.length > 0 &&
  capabilities.every((item) => typeof item === "string" && item.startsWith("browser."));

export function openedTabs(
  tabs: unknown,
  deviceId: string,
  count: number,
): AiInvocationDeviceContext[] | null {
  if (!Array.isArray(tabs) || tabs.length !== count || !deviceId) return null;
  const seen = new Set<string>();
  const out: AiInvocationDeviceContext[] = [];
  for (const raw of tabs as Array<Record<string, unknown>>) {
    const ref = typeof raw?.opaque_ref === "string" ? raw.opaque_ref.trim() : "";
    const metadata = raw?.metadata as Record<string, string | number | boolean> | undefined;
    if (
      raw?.device_id !== deviceId ||
      raw.kind !== "browser_tab" ||
      !ref ||
      ref.length > 256 ||
      seen.has(ref) ||
      !raw.run_grant ||
      !browserOnly(raw.capabilities) ||
      metadata?.app_id !== "browser"
    )
      return null;
    seen.add(ref);
    out.push({
      deviceId,
      kind: "browser_tab",
      opaqueRef: ref,
      displayName: typeof raw.display_name === "string" ? raw.display_name : "",
      capabilities: raw.capabilities as string[],
      metadata,
      runGrant: raw.run_grant as RunDeviceContext["runGrant"],
    });
  }
  return out;
}

export async function joinRunTabs(
  runId: string,
  tabs: AiInvocationDeviceContext[],
  extra: Record<string, string> = {},
): Promise<RunEntry | null> {
  const now = Date.now();
  let joined: RunEntry | null = null;
  await change((runs) => {
    const entry = runs[runId];
    if (!entry) return;
    const added = tabs
      .filter((tab) => !entry.contexts.some((item) => item.opaqueRef === tab.opaqueRef))
      .map((tab) => {
        const context = asContext(tab, now);
        context.metadata = { ...context.metadata, ...extra, window_label: entry.windowLabel };
        return context;
      });
    joined = { ...entry, contexts: [...entry.contexts, ...added], updatedAt: now };
    runs[runId] = joined;
  });
  return joined;
}

export async function adoptChatTab(entry: RunEntry, scopeId: string): Promise<RunEntry | null> {
  if (!entry.conversationId || !entry.agentId) return null;
  const now = Date.now();
  let joined: RunEntry | null = null;
  await change((runs) => {
    const current = runs[entry.runId];
    if (!current) return;
    const earlier = Object.values(runs)
      .filter(
        (run) =>
          run.runId !== current.runId &&
          run.conversationId === current.conversationId &&
          run.agentId === current.agentId &&
          run.account === current.account,
      )
      .sort((a, b) => b.updatedAt - a.updatedAt);
    for (const run of earlier) {
      const tab = run.contexts.find(
        (item) =>
          item.opaqueRef === scopeId &&
          item.kind === "browser_tab" &&
          item.metadata.agentOwned === true &&
          Date.parse(item.expiresAt) > now,
      );
      if (!tab) continue;
      const context = { ...tab, metadata: { ...tab.metadata, window_label: current.windowLabel } };
      joined = { ...current, contexts: [...current.contexts, context], updatedAt: now };
      runs[current.runId] = joined;
      return;
    }
  });
  return joined;
}

export async function leaveRunTab(runId: string, opaqueRef: string) {
  await change((runs) => {
    const entry = runs[runId];
    if (!entry) return;
    runs[runId] = {
      ...entry,
      contexts: entry.contexts.filter((item) => item.opaqueRef !== opaqueRef),
      updatedAt: Date.now(),
    };
  });
}

const locks = new Map<string, Promise<unknown>>();

export function withRunLock<T>(runId: string, work: () => Promise<T>): Promise<T> {
  const turn = (locks.get(runId) ?? Promise.resolve()).then(work, work);
  const settled = turn.catch(() => undefined);
  locks.set(runId, settled);
  void settled.then(() => {
    if (locks.get(runId) === settled) locks.delete(runId);
  });
  return turn;
}

export const contextAllows = (context: RunDeviceContext | undefined, capability: string) =>
  Boolean(context?.capabilities.includes(capability));

const live = (context: RunDeviceContext) => Date.parse(context.expiresAt) > Date.now();

export const contextFor = (entry: RunEntry, scopeId: string, capability: string) =>
  entry.contexts.find(
    (item) => item.opaqueRef === scopeId && live(item) && contextAllows(item, capability),
  );

export function browserScopeAllowed(entry: RunEntry, scopeId: string): boolean {
  if (!entry.agentId) return true;
  for (const item of entry.contexts) {
    if (item.opaqueRef !== scopeId) continue;
    if ((item.metadata.window_label ?? "") !== entry.windowLabel) return false;
    if (item.metadata.app_id === "browser") return true;
  }
  return false;
}

export function scopeTaskId(entry: RunEntry, scopeId: string): string {
  const task = entry.contexts.find((item) => item.opaqueRef === scopeId)?.metadata.task_id;
  return typeof task === "string" && task ? task : entry.taskId;
}

export const sessionTarget = (entry: RunEntry) =>
  entry.contexts.find(
    (item) =>
      item.kind === "workspace" &&
      live(item) &&
      item.metadata.source === "desktop" &&
      contextAllows(item, "browser.session"),
  );

export const ownTabs = (entry: RunEntry, deviceId: string) =>
  entry.contexts.filter(
    (item) =>
      item.kind === "browser_tab" &&
      item.deviceId === deviceId &&
      item.metadata.remote_session === true,
  );
