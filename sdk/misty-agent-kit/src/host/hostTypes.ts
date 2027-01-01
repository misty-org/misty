export interface HostStatusResult {
  remote_control: boolean;
  running: number;
  waiting: number;
  terminals: number;
  engines: number;
  folders?: string[];
}

export interface HostRunInfo {
  run_id: string;
  state: string;
  engine?: string | null;
  agent?: string | null;
  thread?: { space: string; channel: string; thread: string } | null;
  request?: string | null;
  started_at_ms: number;
}

export interface HostEngineSession {
  session: string;
  run_id: string;
  engine: string;
  folder?: string | null;
  open_turn?: string | null;
  waiting: string[];
  request?: string | null;
}

export interface HostRunsResult {
  runs: HostRunInfo[];
  engines: HostEngineSession[];
}

export interface HostTerminalInfo {
  id: string;
  title?: string | null;
  folder?: string;
  seq: number;
  created?: boolean;
  running?: boolean;
}

export interface HostChangesResult {
  git: {
    repo_name: string;
    branch?: string | null;
    ahead?: number | null;
    behind?: number | null;
  } | null;
  files: { status: string; path: string }[];
  diff: string;
  truncated: boolean;
}

export interface HostSubscribeInitial {
  status: HostStatusResult;
  runs: HostRunsResult;
  terminals: HostTerminalInfo[];
}

export type HostStreamEvent =
  | { event: "runs.changed"; running: number; waiting: number; runs: HostRunsResult }
  | {
      event: "terminal.state";
      id: string;
      agent?: string | null;
      state: string;
      title?: string | null;
      custom_label?: string | null;
      resume_command?: string[] | null;
      cwd?: string | null;
    }
  | { event: "terminal.closed"; id: string; code?: number | null }
  | { event: "build.changed"; area: string; change: unknown }
  | { event: "run.interrupted"; run_id: string }
  | {
      event: "engine.output";
      session: string;
      engine_seq?: number;
      seq?: number;
      run_id?: string;
      output: unknown;
    }
  | {
      event: "engine.gate";
      session: string;
      ask?: number;
      run_id?: string;
      request_id?: string;
      gate: unknown;
    }
  | {
      event: "engine.granted";
      session: string;
      grant?: unknown;
      run_id?: string;
      request_id?: string;
    }
  | { event: "engine.closed"; session: string; reason?: string };

export type TerminalStreamEvent =
  | {
      event: "snapshot";
      id: string;
      terminal_seq: number;
      data: string;
      part?: number;
      parts?: number;
    }
  | { event: "output"; id: string; terminal_seq: number; data: string }
  | {
      event: "state";
      id: string;
      agent?: string | null;
      state: string;
      title?: string | null;
      cwd?: string | null;
    }
  | { event: "closed"; id: string; code?: number | null };

export interface HostStreamHandle<TInitial> {
  initial: TInitial;
  streamId: string;
  close: () => void;
}

export type ApprovalDecisionValue =
  "allow_once" | "allow_thread" | "allow_always" | "deny" | "deny_with_note" | "cancel";

export type PlanAnswer = { plan: "approve" } | { plan: "keep_planning"; note?: string };

export type RequestAnswer =
  | {
      kind: "approval";
      answer: {
        decision: ApprovalDecisionValue;
        note?: string;
      };
    }
  | { kind: "input"; answer: unknown }
  | { kind: "plan"; answer: PlanAnswer };

export type ApprovalPolicyMode = "supervised" | "accept_edits" | "auto" | "plan" | "full_access";

export type DeviceKind = "local" | "remote";

export type AuthState = "signed_in" | "signed_out" | "expired" | "unknown";

export interface HostProviderStatus {
  id: string;
  installed: boolean;
  version?: string | null;
  authState: AuthState;
  checkedAtMs: number;
  setupHint?: string | null;
}

export interface HostEnvironmentSummary {
  deviceId: string;
  deviceName: string;
  kind: DeviceKind;
  root?: string | null;
  sandboxProfile?: string | null;
  approvalPolicy: ApprovalPolicyMode;
  allowedFolders: string[];
  requiredProviders: string[];
  path: string;
  loaded: boolean;
}
