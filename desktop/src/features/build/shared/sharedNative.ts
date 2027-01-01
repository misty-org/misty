import { listen } from "@tauri-apps/api/event";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";
import type { ApprovalDecision } from "@features/agents/transcript";
import type { EngineAnswers } from "@misty/agent-kit/turns/questionAnswers";
import type { ChatToShare, SetupStep, SharedWorkspace } from "@misty/live/spaces/sharedWorkspaces";

/** What this computer has of a shared workspace. */
export interface SharedWorkspaceHere {
  workspaceId: string;
  /** The shared checkout, once the project is here. */
  folder: string | null;
  project: { ready: boolean; problem: string | null };
  setup: {
    /** Approved at this version, and every step finished. */
    ready: boolean;
    version: number;
    steps: { argv: string[]; done: boolean }[];
    /** Files the steps run, or that tell agents what to do. Paths inside `folder`. */
    reviewFiles: string[];
    /** The ones that changed since this person approved. */
    changedFiles: string[];
    changed: boolean;
    running: boolean;
    /** Goes back when the steps start, so only what was shown gets approved. */
    fingerprint: string;
  };
}

export interface ShareSuggestion {
  name: string;
  repoUrl: string;
  baseBranch: string;
  branches: string[];
  branch: string;
  setup: SetupStep[];
  canPush: boolean;
  pushProblem: string | null;
}

export interface SharedAgentHere {
  engineId: string;
  name: string;
  installed: boolean;
  signedIn: boolean;
  ready: boolean;
  version: string | null;
  problem: string | null;
  setupHint: string | null;
}

export interface SavedEdits {
  saved: boolean;
  commit: string | null;
  files: number;
  problem: string | null;
}

export interface SetupProgress {
  workspaceId: string;
  /** From 0. */
  step: number;
  /** One line of output, or null when a step starts or ends. */
  line: string | null;
  state: "running" | "done" | "failed" | "stopped";
  exitCode: number | null;
}

const setupEvent = "misty://shared-workspace-setup";

/** What the computer needs to know about a workspace. Who is in it isn't part of that. */
const asked = (workspace: SharedWorkspace) => ({
  id: workspace.id,
  space_id: workspace.space_id,
  name: workspace.name,
  repo_url: workspace.repo_url,
  base_branch: workspace.base_branch,
  branch: workspace.branch,
  setup: workspace.setup,
  setup_version: workspace.setup_version,
  engine_id: workspace.engine_id,
});

export const sharedHere = {
  available: hasTauriInternals,
  suggest: (folder: string) => invoke<ShareSuggestion>("shared_workspace_suggest", { folder }),
  check: (account: string, workspace: SharedWorkspace) =>
    invoke<SharedWorkspaceHere>("shared_workspace_check", { account, workspace: asked(workspace) }),
  getProject: (account: string, workspace: SharedWorkspace) =>
    invoke<SharedWorkspaceHere>("shared_workspace_get_project", {
      account,
      workspace: asked(workspace),
    }),
  /** Calling this is the approval, so only the button under the shown steps may do it. */
  runSetup: (account: string, workspace: SharedWorkspace, fingerprint: string) =>
    invoke<SharedWorkspaceHere>("shared_workspace_run_setup", {
      account,
      workspace: asked(workspace),
      fingerprint,
    }),
  stopSetup: (workspaceId: string) => invoke<null>("shared_workspace_stop_setup", { workspaceId }),
  agent: (engineId: string, refresh = false) =>
    invoke<SharedAgentHere>("shared_workspace_agent", { engineId, refresh }),
  saveEdits: (workspace: SharedWorkspace) =>
    invoke<SavedEdits>("shared_workspace_save_edits", { workspace: asked(workspace) }),
  approve: (turnId: string, requestId: string, decision: ApprovalDecision) =>
    invoke<null>("shared_workspace_answer", { turnId, requestId, decision }),
  /** `null` skips the question. */
  answer: (turnId: string, requestId: string, answers: EngineAnswers | null) =>
    invoke<null>("shared_workspace_answer", { turnId, requestId, answers }),
  exportChat: (account: string, conversationId: string) =>
    invoke<ChatToShare>("shared_workspace_export_chat", { account, conversationId }),
  leave: (account: string, workspaceId: string, deleteFiles: boolean) =>
    invoke<{ deleted: boolean; problem: string | null }>("shared_workspace_leave", {
      account,
      workspaceId,
      deleteFiles,
    }),
};

/** Follows the setup steps of one workspace while they run here. Returns what ends it. */
export function onSetupProgress(workspaceId: string, hear: (progress: SetupProgress) => void) {
  if (!hasTauriInternals()) return () => {};
  const stop = listen<SetupProgress>(setupEvent, ({ payload }) => {
    if (payload.workspaceId === workspaceId) hear(payload);
  });
  return () => void stop.then((end) => end()).catch(() => undefined);
}

/** Commands fail with a plain sentence, sometimes with its kind in front: `no_remote: …`. */
export function nativeProblem(error: unknown): { kind: string; line: string } {
  const text = error instanceof Error ? error.message : String(error);
  const kind = /^([a-z_]+): /.exec(text)?.[1] ?? "";
  return { kind, line: kind ? text.slice(kind.length + 2) : text };
}
