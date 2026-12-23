import { useSyncExternalStore } from "react";
import type { EngineRunFile } from "@/features/agents";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export type SessionViewMode = "chat" | "terminal";

/** The running session a workspace shows in place of its own page. */
export interface WorkspaceSession {
  kind: "agent" | "terminal";
  title: string;
  provider?: string;
  target: string;
  mode: SessionViewMode;
}

type SessionByWorkspace = Record<string, WorkspaceSession>;

function normalize(raw: unknown): SessionByWorkspace | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const kept: SessionByWorkspace = {};
  for (const [workspace, value] of Object.entries(raw as Record<string, unknown>)) {
    const session = value as Partial<WorkspaceSession> | null;
    if (!workspace || !session || typeof session.target !== "string" || !session.target) continue;
    if (session.kind !== "agent" && session.kind !== "terminal") continue;
    kept[workspace] = {
      kind: session.kind,
      title: typeof session.title === "string" ? session.title.slice(0, 120) : "",
      ...(typeof session.provider === "string" ? { provider: session.provider } : {}),
      target: session.target,
      mode: session.mode === "chat" ? "chat" : "terminal",
    };
  }
  return kept;
}

const sessions = createDeviceSettingMap<SessionByWorkspace>({
  scope: "shell.workspace-session.v1",
  normalize,
});

export const useWorkspaceSession = (scope: string, workspace: string) =>
  useSyncExternalStore(sessions.subscribe, () => sessions.get(scope)?.[workspace]);

export function showWorkspaceSession(scope: string, workspace: string, session: WorkspaceSession) {
  sessions.set(scope, (current) => ({ ...current, [workspace]: session }));
}

// In-memory only: prompts never enter device storage or leave this window.
const stagedPrompts = new Map<string, string>();
const stagedFiles = new Map<string, EngineRunFile[]>();
const autoSendAttempted = new Set<string>();

export function stageWorkspacePrompt(
  sessionId: string,
  prompt: string,
  files: EngineRunFile[] = [],
) {
  const trimmed = prompt.trim();
  if (sessionId && trimmed) {
    stagedPrompts.set(sessionId, trimmed);
    stagedFiles.set(sessionId, files);
    autoSendAttempted.delete(sessionId);
  }
}

export function readWorkspacePrompt(sessionId: string): string | undefined {
  return stagedPrompts.get(sessionId);
}

/** The files that go with it. They stay until the prompt was sent or dropped. */
export const workspacePromptFiles = (sessionId: string) => stagedFiles.get(sessionId);

export function canAutoSendWorkspacePrompt(sessionId: string): boolean {
  return stagedPrompts.has(sessionId) && !autoSendAttempted.has(sessionId);
}

/** Atomically claims a staged prompt for one-shot auto-send so concurrent effects cannot double-send. */
export function claimWorkspacePrompt(sessionId: string): string | undefined {
  if (!sessionId || autoSendAttempted.has(sessionId)) return undefined;
  const prompt = stagedPrompts.get(sessionId);
  if (!prompt) return undefined;
  autoSendAttempted.add(sessionId);
  stagedPrompts.delete(sessionId);
  return prompt;
}

/** Restores a prompt after a failed auto-send without re-enabling automatic retries. */
export function restoreWorkspacePrompt(sessionId: string, prompt: string) {
  if (sessionId && prompt) stagedPrompts.set(sessionId, prompt);
}

export function clearWorkspacePrompt(sessionId: string) {
  stagedPrompts.delete(sessionId);
  stagedFiles.delete(sessionId);
  autoSendAttempted.delete(sessionId);
}

/** Goes back to the workspace's own page. The session keeps running. */
export function leaveWorkspaceSession(scope: string, workspace: string, keepPrompt = false) {
  sessions.set(scope, (current) => {
    const target = current?.[workspace]?.target;
    if (target && !keepPrompt) clearWorkspacePrompt(target);
    const next = { ...current };
    delete next[workspace];
    return next;
  });
}
