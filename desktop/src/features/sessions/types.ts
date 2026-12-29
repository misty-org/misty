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
}

/** Whether an agent works in a terminal, rather than only a shell. */
export const runsAgent = ({ agent }: { agent?: string | null }) => Boolean(agent?.trim());

/**
 * A terminal the person opened, so an agent in it is one they started there and never has a chat. An
 * older Misty kept a terminal behind a chat, with `agent-` in its ID, and that one can still have one.
 */
export const isOwnTerminal = (id: string) =>
  id.startsWith("mode-terminal-") && !id.startsWith("mode-terminal-agent-");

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
