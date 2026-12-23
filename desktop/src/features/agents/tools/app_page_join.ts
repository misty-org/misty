import { deviceOffline, notAllowed } from "./device_failures";
import { appPageOfScope } from "@/features/agents/tabs/app_page_scopes";
import { browserSessionMs, buildDeviceJob, settleDeviceJob } from "./device_job";
import type { LocalToolRequest } from "./host";
import {
  joinRunTabs,
  loadRunEntry,
  openedTabs,
  sessionTarget,
  withRunLock,
  type RunEntry,
} from "./run_contexts";
import { computerName, requireDesktopRun } from "./screen_tools";

export async function handOver(
  entry: RunEntry,
  request: LocalToolRequest,
  scopeId: string,
  reason: string,
  marks: Record<string, string>,
) {
  const target = sessionTarget(entry);
  if (!target) throw notAllowed();
  const name = await computerName();
  const outcome = await settleDeviceJob(
    buildDeviceJob({
      entry,
      context: target,
      callId: request.callId,
      node: "browser_session",
      operation: "browser.session",
      input: {
        scopeId: target.opaqueRef,
        reason,
        conversationId: entry.conversationId,
        useScope: scopeId,
      },
      config: { agentId: entry.agentId || "misty-unified" },
      waitMs: browserSessionMs,
    }),
    request.signal,
  );
  if (!outcome.ok) throw deviceOffline(name, "couldn't hand over that page.");
  const tabs = openedTabs(outcome.output.tabs, target.deviceId, 1);
  if (!tabs) throw deviceOffline(name, "returned an invalid browser session.");
  return joinRunTabs(entry.runId, tabs, marks);
}

export async function joinAppPage(
  request: LocalToolRequest,
  started: RunEntry,
  scopeId: string,
): Promise<RunEntry | null> {
  requireDesktopRun(started);
  const page = appPageOfScope(scopeId);
  if (!page) return null;
  return withRunLock(started.runId, async () => {
    const entry = await loadRunEntry(started.runId);
    if (!entry || !sessionTarget(entry)) throw notAllowed();
    if (entry.contexts.some((item) => item.opaqueRef === scopeId)) return entry;
    return handOver(entry, request, scopeId, `Working in ${page.appName}`, { app_page: "true" });
  });
}
