import { invoke } from "@tauri-apps/api/core";
import { personStore } from "@/features/browser";
import { browserHomeUrl } from "@/features/app-windows";
import { devicesNative } from "@/features/devices";
import {
  agentPageBounds,
  agentTabsForTask,
  trackAgentTab,
} from "@/features/agents/tabs/agent_tabs";
import { browserTabAgentFileCapabilities } from "@/features/agents/tabs/browser_tab_capabilities";
import { addHostedChildViews, type HostedSession } from "./hosted_sessions_state";
import { unwrapSearchRedirect } from "@/features/agents/programs/search_redirect";
import { ensureAgentDevice } from "@/features/agents/personal/use_agent_device_store";
import { agentsDeviceSnapshot } from "@/features/agents/personal/use_agents_store";
import {
  DeviceOperationNotAttempted,
  type ClaimedWorkflowNodeJob,
} from "@/features/agents/runs/jobs/worker_browser_jobs";

export const maxOwnTabs = 32;

export async function openSessionTab(
  session: HostedSession,
  url: string,
  signal: AbortSignal,
): Promise<string> {
  const id = `agent-${crypto.randomUUID()}`;
  const scopeId = `agent-scope-${crypto.randomUUID()}`;
  try {
    signal.throwIfAborted();
    await invoke("browser_webview_create", {
      request: {
        id,
        scopeId,
        url,
        originSpaceId: "",
        personStore: personStore() || undefined,
        agentRunId: session.runId,
        ...agentPageBounds(),
      },
    });
    await invoke("agent_workspace_bind_scope", { taskId: session.taskId, scopeId });
    await invoke("browser_webview_hide", { request: { id, keepLive: true } });
    await invoke("browser_webview_await_load", { request: { id } }).catch(() => false);
  } catch (error) {
    await invoke("browser_webview_close", { request: { id } }).catch(() => undefined);
    throw new DeviceOperationNotAttempted(error);
  }
  addHostedChildViews(session.taskId, [id], [scopeId]);
  trackAgentTab({
    scopeId,
    viewId: id,
    taskId: session.taskId,
    runId: session.runId,
    url,
    conversationId: session.conversationId,
  });
  return scopeId;
}

export function tabShowing(taskId: string, url: string): string | undefined {
  const key = (value: string) => {
    try {
      const parsed = new URL(value);
      parsed.hash = "";
      return parsed.href.replace(/\/$/, "");
    } catch {
      return value;
    }
  };
  return agentTabsForTask(taskId).find((tab) => tab.url && key(tab.url) === key(url))?.scopeId;
}

export function startUrl(value: unknown): string {
  if (typeof value !== "string" || !value) return browserHomeUrl();
  try {
    const url = new URL(unwrapSearchRedirect(value));
    return url.protocol === "https:" || url.protocol === "http:" ? url.href : browserHomeUrl();
  } catch {
    return browserHomeUrl();
  }
}

export async function signedSessionTab(
  job: ClaimedWorkflowNodeJob["job"],
  tabScope: string,
  taskId: string,
): Promise<Record<string, unknown>> {
  const agentId = String((job.config as { agentId?: unknown } | undefined)?.agentId ?? "");
  const snapshot = await agentsDeviceSnapshot();
  if (!snapshot.device) throw new DeviceOperationNotAttempted(new Error("device_unavailable"));
  const device = await ensureAgentDevice(snapshot.device);
  const [grant] = await devicesNative.signRunGrants([
    {
      agentId,
      capabilities: [...browserTabAgentFileCapabilities].sort(),
      scopes: [tabScope],
    },
  ]);
  return {
    tabs: [
      {
        device_id: device.id,
        kind: "browser_tab",
        opaque_ref: tabScope,
        display_name: `Browser on ${snapshot.device.displayName || "this device"}`,
        capabilities: browserTabAgentFileCapabilities,
        metadata: {
          kind: "browser_tab",
          app_id: "browser",
          label: snapshot.device.displayName || "Browser",
          agentOwned: true,
          remote_session: true,
          task_id: taskId,
        },
        run_grant: grant,
      },
    ],
  };
}
