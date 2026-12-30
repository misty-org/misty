import { listen } from "@tauri-apps/api/event";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "./invoke";

export interface BackgroundCommandItem {
  id: string;
  toolUseId?: string;
  kind: "command" | "monitor";
  label: string;
  command?: string;
  cwd?: string;
  pid?: number;
  status: "running" | "completed" | "failed" | "stopped";
  outputTail: string;
  startedAtMs: number;
  endedAtMs?: number;
  stoppable: boolean;
  managed?: boolean;
  notifyOnOutput?: boolean;
  notifyOnExit?: boolean;
}

export interface ManagedCommandEvent {
  kind: "output" | "exit";
  conversationId: string;
  id: string;
  label: string;
  preview?: string;
  status?: string;
}

export interface BackgroundSubagentItem {
  id: string;
  toolUseId?: string;
  label: string;
  status: "running" | "completed" | "failed" | "stopped";
  outputTail: string;
  startedAtMs: number;
  endedAtMs?: number;
  agentType?: string;
  childSessionId?: string;
  stoppable: boolean;
}

export interface BackgroundScheduledJobItem {
  id: string;
  cron: string;
  prompt: string;
  description?: string;
  recurring: boolean;
  timezone?: string;
  createdAtMs: number;
  nextRunAtMs?: number;
  status: string;
}

export interface BackgroundWakeItem {
  id: string;
  kind: string;
  facts: string;
  state: string;
  family: string;
  runId: string;
  createdAtMs: number;
}

export interface BackgroundWorkflowItem {
  id: string;
  workflowId: string;
  workflowName: string;
  trigger: string;
  status: string;
  startedAtMs: number;
}

export interface BackgroundWorkSnapshot {
  conversationId: string;
  engine?: string;
  liveSession: boolean;
  commands: BackgroundCommandItem[];
  subagents: BackgroundSubagentItem[];
  scheduledJobs: BackgroundScheduledJobItem[];
  wakes: BackgroundWakeItem[];
  workflows: BackgroundWorkflowItem[];
  subagentSessions: Record<string, string>;
}

export interface StopAllBackgroundResult {
  stoppedCommands: number;
  stoppedSubagents: number;
  cancelledJobs: number;
  cancelledWakes: number;
  stoppedWorkflows: number;
  totalStopped: number;
}

export type BackgroundStopKind =
  "command" | "monitor" | "subagent" | "task" | "scheduled_job" | "wake" | "workflow";

export interface SubagentContinueRequest {
  sourceConversationId: string;
  targetConversationId: string;
  engine: string;
  folder: string;
  subagentId: string;
  subagentSessionId?: string | null;
}

export interface SubagentContinueResult {
  mode: "subagent_native_fork" | "fallback";
  nativeSessionId?: string;
  note?: string;
}

const emptySnapshot = (conversationId: string): BackgroundWorkSnapshot => ({
  conversationId,
  liveSession: false,
  commands: [],
  subagents: [],
  scheduledJobs: [],
  wakes: [],
  workflows: [],
  subagentSessions: {},
});

export async function backgroundWorkList(conversationId: string): Promise<BackgroundWorkSnapshot> {
  if (!conversationId || !hasTauriInternals()) {
    return emptySnapshot(conversationId);
  }
  return invoke<BackgroundWorkSnapshot>("background_work_list", { conversationId });
}

export async function backgroundWorkStop(
  conversationId: string,
  kind: BackgroundStopKind,
  id: string,
): Promise<void> {
  if (!hasTauriInternals()) return;
  await invoke<void>("background_work_stop", { conversationId, kind, id });
}

export async function backgroundWorkStopAll(
  conversationId: string,
): Promise<StopAllBackgroundResult> {
  if (!hasTauriInternals()) {
    return {
      stoppedCommands: 0,
      stoppedSubagents: 0,
      cancelledJobs: 0,
      cancelledWakes: 0,
      stoppedWorkflows: 0,
      totalStopped: 0,
    };
  }
  return invoke<StopAllBackgroundResult>("background_work_stop_all", { conversationId });
}

export async function subagentContinuePrepare(
  request: SubagentContinueRequest,
): Promise<SubagentContinueResult> {
  if (!hasTauriInternals()) {
    return { mode: "fallback" };
  }
  return invoke<SubagentContinueResult>("subagent_continue_prepare", { request });
}

export async function backgroundCommandStart(params: {
  conversationId: string;
  folder: string;
  command: string;
  label?: string;
  monitor?: boolean;
  notifyOnOutput?: boolean;
  notifyOnExit?: boolean;
}): Promise<BackgroundCommandItem> {
  return invoke<BackgroundCommandItem>("background_command_start", params);
}

export async function backgroundCommandAction(params: {
  conversationId: string;
  id: string;
  action: "restart" | "stop" | "delete" | "update_notify";
  folder?: string;
  command?: string;
  label?: string;
  notifyOnOutput?: boolean;
  notifyOnExit?: boolean;
}): Promise<BackgroundCommandItem | null> {
  return invoke<BackgroundCommandItem | null>("background_command_action", params);
}

export function listenManagedCommandEvents(
  handler: (event: ManagedCommandEvent) => void,
): () => void {
  if (!hasTauriInternals()) return () => {};
  let unlisten: (() => void) | undefined;
  let active = true;
  void listen<ManagedCommandEvent>("misty:managed-command-event", (ev) => {
    if (active && ev.payload) handler(ev.payload);
  }).then((fn) => {
    if (active) unlisten = fn;
    else fn();
  });
  return () => {
    active = false;
    unlisten?.();
  };
}
