export type UnifiedSessionStatus = "needs_you" | "working" | "idle";

export interface AgentSession {
  sessionId: string;
  account: string;
  workspaceId: string;
  workspaceName: string;
  checkoutId: string;
  activeDeviceId: string;
  activeDeviceName?: string;
  ownerLeaseEpoch: number;
  agentName: string;
  provider: string;
  model: string;
  status: UnifiedSessionStatus;
  statusDetail: string;
  linkedSpaceId?: string | null;
  linkedTaskKey?: string | null;
  archived: boolean;
  createdAt: number;
  lastActivityAt: number;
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
