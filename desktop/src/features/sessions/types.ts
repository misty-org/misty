export type UnifiedSessionStatus = "needs_you" | "working" | "idle";

export type RuntimeBindingKind = "agent_engine" | "terminal_pty";

export interface RuntimeBinding {
  bindingId: string;
  sessionId: string;
  deviceId: string;
  kind: RuntimeBindingKind;
  nativeSessionId?: string | null;
  ptyId?: string | null;
  alive: boolean;
  updatedAt: number;
}

export interface AgentSession {
  sessionId: string;
  account: string;
  workspaceId: string;
  workspaceName: string;
  checkoutId: string;
  checkoutLabel?: string;
  activeDeviceId: string;
  activeDeviceName?: string;
  ownerLeaseEpoch: number;
  agentName: string;
  provider: string;
  model: string;
  status: UnifiedSessionStatus;
  statusDetail: string;
  linkedTaskId?: string | null;
  linkedSpaceId?: string | null;
  linkedTaskKey?: string | null;
  archived: boolean;
  createdAt: number;
  lastActivityAt: number;
  bindings: RuntimeBinding[];
}

export interface RawLiveTerminalSession {
  id: string;
  agent?: string | null;
  state?: string | null;
  title?: string | null;
  customLabel?: string | null;
  folder?: string | null;
  sessionId?: string | null;
  deviceId?: string | null;
  deviceName?: string | null;
}

/**
 * Strictly distinguishes real agent sessions from ordinary shell terminals.
 * Ordinary shells (`mode-terminal-shell-*`, scratch terminals without an agent)
 * are NEVER included in `SessionRegistry`, `Work` sidebar `Agents`, or `AgentBoardPopup`.
 */
export function isAgentRuntimeSession(raw: RawLiveTerminalSession): boolean {
  if (raw.sessionId && raw.sessionId.startsWith("sess_")) return true;
  if (raw.agent && raw.agent.trim().length > 0) return true;
  if (raw.id.startsWith("mode-terminal-agent-")) return true;
  if (raw.id.startsWith("bridge-agent-") || raw.id.startsWith("paired-agent-")) return true;
  return false;
}

/**
 * Single authoritative 3-bucket status classifier shared by:
 * - Work sidebar `Agents`
 * - `AgentBoardPopup`
 * - Overview & Task execution badges
 *
 * Strictly returns `"needs_you" | "working" | "idle"`. Never emits a `"done"` bucket.
 */
export function classifySessionStatus(rawState?: string | null): UnifiedSessionStatus {
  const normalized = (rawState ?? "").trim().toLowerCase();
  if (
    normalized === "needs_you" ||
    normalized === "needs-you" ||
    normalized === "needs_input" ||
    normalized === "blocked" ||
    normalized === "approval" ||
    normalized === "waiting_approval" ||
    normalized === "question" ||
    normalized === "handoff_blocked" ||
    normalized === "error"
  ) {
    return "needs_you";
  }
  if (
    normalized === "working" ||
    normalized === "running" ||
    normalized === "queued" ||
    normalized === "starting" ||
    normalized === "compacting" ||
    normalized === "handing_off"
  ) {
    return "working";
  }
  return "idle";
}

export function inferBindingKind(id: string): RuntimeBindingKind {
  if (
    id.startsWith("bridge-") ||
    id.startsWith("paired:") ||
    id.startsWith("cloud:") ||
    id.startsWith("mode-terminal-")
  ) {
    return "terminal_pty";
  }
  return "agent_engine";
}
