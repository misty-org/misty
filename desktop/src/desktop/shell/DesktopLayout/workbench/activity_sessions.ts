import type { ResourceSession } from "@misty/ui";
import {
  botWorkspaceId,
  classifySessionStatus,
  isAgentRuntimeSession,
  type AgentSession,
  type BotRecord,
  type UnifiedSessionStatus,
} from "@/features/sessions";
import type { AgentRow } from "@/features/work/WorkspaceAgentGroups";

function bucketLabel(status: UnifiedSessionStatus): "Needs you" | "Working" | "Idle" {
  return status === "needs_you" ? "Needs you" : status === "working" ? "Working" : "Idle";
}

function resourceStateFor(status: UnifiedSessionStatus): ResourceSession["state"] {
  return status === "needs_you" ? "blocked" : status === "working" ? "working" : "idle";
}

function mergeStatus(a: UnifiedSessionStatus, b?: UnifiedSessionStatus): UnifiedSessionStatus {
  if (a === "needs_you" || b === "needs_you") return "needs_you";
  if (a === "working" || b === "working") return "working";
  return "idle";
}

function canonicalRuntimeId(session: AgentSession): string {
  const aliveBinding = session.bindings.find((b) => b.alive && (b.ptyId || b.bindingId));
  if (aliveBinding) return aliveBinding.ptyId || aliveBinding.bindingId;
  const anyBinding = session.bindings.find((b) => b.ptyId || b.bindingId);
  return anyBinding?.ptyId || anyBinding?.bindingId || session.sessionId;
}

/**
 * Merges live structured sessions from `useSessionRegistry`, live workspace card sessions,
 * and persistent Bots into the 3 Activity buckets (`Needs you`, `Working`, `Idle`).
 * Strictly excludes ordinary shell terminals via `isAgentRuntimeSession` and guarantees
 * zero duplicate rows for the same session.
 */
export function buildActivityGroups<
  Catalog extends { items: readonly { id: string; name: string; archived?: boolean }[] },
  Card extends { sessions: readonly ResourceSession[] },
>({
  catalog,
  cards,
  sessionsById,
  bots,
  botStatuses,
}: {
  catalog: Catalog;
  cards: ReadonlyMap<string, Card>;
  sessionsById: Readonly<Record<string, AgentSession>>;
  bots: readonly BotRecord[];
  botStatuses: ReadonlyMap<string, UnifiedSessionStatus>;
}): { groups: Record<string, AgentRow[]>; count: number; workspaceCounts: Map<string, number> } {
  const groups: Record<string, AgentRow[]> = { "Needs you": [], Working: [], Idle: [] };
  const activeWorkspaces = new Map<string, string>();
  const archivedWorkspaces = new Set<string>();
  for (const entry of catalog.items) {
    if (entry.archived) archivedWorkspaces.add(entry.id);
    else activeWorkspaces.set(entry.id, entry.name);
  }

  const botSessionIds = new Set(bots.map((b) => b.sessionId));

  // Index live card agent sessions by runtime ID so registry rows can merge live PTY status.
  const liveCardById = new Map<
    string,
    { workspaceId: string; name: string; session: ResourceSession }
  >();
  for (const entry of catalog.items) {
    if (entry.archived) continue;
    for (const session of cards.get(entry.id)?.sessions ?? []) {
      if (!isAgentRuntimeSession({ id: session.id, agent: session.agent, state: session.state })) {
        continue;
      }
      if (!liveCardById.has(session.id)) {
        liveCardById.set(session.id, { workspaceId: entry.id, name: entry.name, session });
      }
    }
  }

  const seenIds = new Set<string>();
  let count = 0;

  const markSeen = (session: AgentSession, runtimeId: string) => {
    seenIds.add(session.sessionId);
    seenIds.add(runtimeId);
    for (const binding of session.bindings) {
      if (binding.bindingId) seenIds.add(binding.bindingId);
      if (binding.ptyId) seenIds.add(binding.ptyId);
      if (binding.nativeSessionId) seenIds.add(binding.nativeSessionId);
    }
  };

  // 1. Live structured sessions from SessionRegistry (authoritative source).
  const registrySessions = Object.values(sessionsById).sort(
    (a, b) => b.lastActivityAt - a.lastActivityAt,
  );
  for (const reg of registrySessions) {
    if (reg.archived) continue;
    if (botSessionIds.has(reg.sessionId)) continue;
    if (archivedWorkspaces.has(reg.workspaceId)) continue;

    const runtimeId = canonicalRuntimeId(reg);
    if (
      !isAgentRuntimeSession({
        id: runtimeId,
        sessionId: reg.sessionId,
        agent: reg.provider || reg.agentName,
        state: reg.status,
      })
    ) {
      continue;
    }

    const alreadySeen =
      seenIds.has(reg.sessionId) ||
      seenIds.has(runtimeId) ||
      reg.bindings.some(
        (b) =>
          (b.bindingId && seenIds.has(b.bindingId)) ||
          (b.ptyId && seenIds.has(b.ptyId)) ||
          (b.nativeSessionId && seenIds.has(b.nativeSessionId)),
      );
    if (alreadySeen) continue;

    const matchedCard =
      liveCardById.get(runtimeId) ??
      reg.bindings
        .map(
          (b) => (b.ptyId ? liveCardById.get(b.ptyId) : undefined) ?? liveCardById.get(b.bindingId),
        )
        .find(Boolean);

    // Drop stale registry sessions whose workspace is unavailable or deleted on this computer.
    if (!activeWorkspaces.has(reg.workspaceId) && !matchedCard) continue;

    // Drop stale PTY-mirrored sessions whose live terminal is no longer running in any card.
    if (reg.sessionId.startsWith("sess_pty_") && !matchedCard) continue;

    const regStatus = classifySessionStatus(reg.status);
    const cardStatus = matchedCard ? classifySessionStatus(matchedCard.session.state) : undefined;
    const status = mergeStatus(regStatus, cardStatus);
    const workspaceId = matchedCard?.workspaceId ?? reg.workspaceId;
    const workspaceName =
      activeWorkspaces.get(workspaceId) ?? matchedCard?.name ?? reg.workspaceName ?? "Workspace";

    markSeen(reg, runtimeId);
    count += 1;

    groups[bucketLabel(status)]!.push({
      workspaceId,
      name: workspaceName,
      session: {
        id: runtimeId,
        agent: reg.provider || matchedCard?.session.agent || reg.agentName,
        label: reg.agentName || matchedCard?.session.label || reg.provider || "Agent",
        state: resourceStateFor(status),
        workspace: workspaceId,
        folder: matchedCard?.session.folder ?? "",
        binding: "bound",
      } as ResourceSession,
    });
  }

  // 2. Remaining live agent sessions from workspace cards not yet reconciled in SessionRegistry.
  for (const [id, item] of liveCardById) {
    if (seenIds.has(id)) continue;
    seenIds.add(id);
    count += 1;
    const status = classifySessionStatus(item.session.state);
    groups[bucketLabel(status)]!.push({
      workspaceId: item.workspaceId,
      name: item.name,
      session: item.session,
    });
  }

  // 3. Persistent Bots (deduplicated by botId and sessionId).
  for (const bot of bots) {
    if (bot.archived || seenIds.has(bot.sessionId) || seenIds.has(bot.botId)) continue;
    const status = botStatuses.get(bot.sessionId) ?? "idle";
    // Idle Bots already live in the Bots section right above — only surface them
    // in Activity when they are actively working or need attention.
    if (status === "idle") continue;
    seenIds.add(bot.sessionId);
    seenIds.add(bot.botId);
    count += 1;
    groups[bucketLabel(status)]!.push({
      workspaceId: botWorkspaceId(bot.botId),
      name: bot.deviceName || bot.deviceId || "Choose a device",
      isBot: true,
      avatar: bot.avatar,
      session: {
        id: bot.sessionId,
        agent: bot.provider,
        label: bot.name,
        state: resourceStateFor(status),
        workspace: botWorkspaceId(bot.botId),
        folder: bot.locationOverride || "",
        binding: "bound",
      } as ResourceSession,
    });
  }

  const workspaceCounts = new Map<string, number>();
  for (const rows of Object.values(groups)) {
    for (const { workspaceId, isBot } of rows) {
      if (!isBot) workspaceCounts.set(workspaceId, (workspaceCounts.get(workspaceId) ?? 0) + 1);
    }
  }
  return { groups, count, workspaceCounts };
}
