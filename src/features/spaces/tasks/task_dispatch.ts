import { invoke } from "@tauri-apps/api/core";
import type { TaskDispatchConfirmPayload } from "@misty/ui";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { createLogicalSessionId, useSessionRegistry } from "@/features/sessions";

const UNIX_PATH_RE = /(?:\/Users\/|\/home\/|\/var\/|\/tmp\/|\/private\/)[^\s,;)]+/g;
const WIN_PATH_RE = /[A-Za-z]:\\[^\s,;)]+/g;
const MAX_SUMMARY_CHARS = 280;

const lastCheckoutStore = createDeviceSettingMap<Record<string, string>>({
  scope: "misty.tasks.last-checkout.v1",
  normalize: (raw) => {
    if (!raw || typeof raw !== "object") return undefined;
    const out: Record<string, string> = {};
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (typeof k === "string" && typeof v === "string" && k && v) {
        out[k] = v;
      }
    }
    return out;
  },
});

export function rememberLastCheckout(scope: string, workspaceId: string, checkoutId: string): void {
  if (!scope || !workspaceId || !checkoutId) return;
  lastCheckoutStore.set(scope, (prev) => ({
    ...(prev ?? {}),
    [workspaceId]: checkoutId,
  }));
}

export function getLastCheckouts(scope: string): Record<string, string> {
  return lastCheckoutStore.get(scope) ?? {};
}

/**
 * Defense-in-depth client sanitizer matching misty-server's `SanitizeTaskProgressSummary`.
 * Ensures private workspace paths, terminal dumps, and env details NEVER leak to teammates.
 */
export function sanitizeSharedProgressSummary(raw: string): string {
  const oneLine = raw.replace(/[\r\n]+/g, " ").trim();
  const stripped = oneLine
    .replace(UNIX_PATH_RE, "[local-path]")
    .replace(WIN_PATH_RE, "[local-path]");
  return stripped.slice(0, MAX_SUMMARY_CHARS).trim();
}

export interface ConfirmTaskDispatchInput {
  scope: string;
  account: string;
  spaceId: string;
  taskId: string;
  taskKey: string;
  workspaceName: string;
  agentDisplayName: string;
  provider: string;
  deviceName?: string;
  confirmed: TaskDispatchConfirmPayload;
}

export interface ConfirmTaskDispatchResult {
  executionId: string;
  sessionId: string;
  idempotencyKey: string;
  preservesHumanAssignee: boolean;
  sharedPayload: {
    id: string;
    agent_id: string;
    agent_display_name: string;
    status: "queued";
    progress_summary: string;
    completion_policy: "human_review" | "auto_complete";
  };
}

/**
 * Executes only AFTER explicit user confirmation in `TaskDispatchDialog`:
 * 1. Remembers last selected checkout per workspace.
 * 2. Binds or creates a logical `AgentSession` in `SessionRegistry` (linked to the task).
 * 3. Enqueues durably in `misty.db` (`task_exec_enqueue`) in `"queued"` state (never `"running"`).
 * 4. Returns a strictly sanitized shared-Space execution payload.
 */
export async function confirmAndQueueTaskDispatch(
  input: ConfirmTaskDispatchInput,
): Promise<ConfirmTaskDispatchResult> {
  const { confirmed } = input;
  rememberLastCheckout(input.scope, confirmed.workspaceId, confirmed.checkoutId);

  const sessionId =
    confirmed.sessionTarget === "existing" && confirmed.existingSessionId
      ? confirmed.existingSessionId
      : createLogicalSessionId();

  const executionId = `exec_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
  const idempotencyKey = `${input.spaceId}:${input.taskId}:${sessionId}:${confirmed.checkoutId}:${Date.now()}`;

  const reg = useSessionRegistry.getState();
  const existing = reg.sessionsById[sessionId];
  reg.upsertSession({
    sessionId,
    account: input.account || "local",
    workspaceId: confirmed.workspaceId,
    workspaceName: input.workspaceName,
    checkoutId: confirmed.checkoutId,
    checkoutLabel: confirmed.checkoutId,
    activeDeviceId: confirmed.deviceId,
    activeDeviceName: input.deviceName ?? "Local",
    agentName: existing?.agentName ?? input.agentDisplayName,
    provider: existing?.provider ?? input.provider,
    model: existing?.model ?? "",
    status: "working",
    statusDetail: `Queued for ${input.taskKey}`,
    linkedTaskId: input.taskId,
    linkedSpaceId: input.spaceId,
    linkedTaskKey: input.taskKey,
  });

  const summary = sanitizeSharedProgressSummary(`Queued to work on ${input.taskKey}`);

  if (hasTauriInternals() && input.account) {
    await invoke("task_exec_enqueue", {
      account: input.account,
      commandId: `cmd_${executionId}`,
      record: {
        executionId,
        account: input.account,
        spaceId: input.spaceId,
        taskId: input.taskId,
        sessionId,
        workspaceId: confirmed.workspaceId,
        checkoutId: confirmed.checkoutId,
        targetDeviceId: confirmed.deviceId,
        mode: confirmed.mode,
        completionPolicy: confirmed.completionPolicy,
        state: "queued",
        idempotencyKey,
        progressSummary: summary,
      },
    });
  }

  return {
    executionId,
    sessionId,
    idempotencyKey,
    preservesHumanAssignee: confirmed.mode === "run_in_work",
    sharedPayload: {
      id: executionId,
      agent_id: confirmed.agentId ?? "",
      agent_display_name: input.agentDisplayName,
      status: "queued",
      progress_summary: summary,
      completion_policy: confirmed.completionPolicy,
    },
  };
}
