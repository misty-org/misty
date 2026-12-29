import { Fragment, useState, type ReactNode } from "react";
import {
  BotIcon,
  Mark,
  NavGroupHeading,
  NavList,
  NavRow,
  NavRowLabel,
  cn,
  hasMark,
  type ResourceSession,
} from "@misty/ui";
import { agentIdOf } from "@misty/work/engines/engine_names";
import {
  classifySessionStatus,
  runsAgent,
  type UnifiedSessionStatus,
} from "@/features/sessions/types";
import { botWorkspaceId, parseBotWorkspaceId, type BotRecord } from "@misty/work/bots/bot_identity";
export type AgentRow = {
  workspaceId: string;
  name: string;
  session: ResourceSession;
  /** The agent runs in a terminal and has no chat, so that terminal opens. */
  inTerminal?: boolean;
  isBot?: boolean;
  avatar?: string | null;
};
type Navigation = { renderRow(row: AgentRow): ReactNode };

function engineMarkFor(agent: string | undefined): string | undefined {
  if (!agent) return undefined;
  const raw = agentIdOf(agent);
  if (hasMark(`engine:${raw}`)) return `engine:${raw}`;
  if (raw.includes("claude") && hasMark("engine:claude")) return "engine:claude";
  if (raw.includes("codex") && hasMark("engine:codex")) return "engine:codex";
  if (raw.includes("gemini") && hasMark("engine:gemini")) return "engine:gemini";
  if (raw.includes("grok") && hasMark("engine:grok")) return "engine:grok";
  if (raw.includes("opencode") && hasMark("engine:opencode")) return "engine:opencode";
  return undefined;
}

export function AgentRowButton({
  row,
  current,
  onOpen,
}: {
  row: AgentRow;
  current?: boolean;
  onOpen(): void;
}) {
  const { session, name, isBot, workspaceId, avatar } = row;
  const title = session.label || session.agent || (isBot ? "Bot" : "Agent");
  const botState =
    session.state === "blocked" ? "needs_you" : session.state === "working" ? "working" : "idle";
  const mark = engineMarkFor(session.agent || session.label);
  return (
    <NavRow
      hover="fill"
      current={current}
      aria-label={isBot ? `${title}, Bot on ${name}` : `${title} in ${name}`}
      onClick={onOpen}
    >
      {isBot ? (
        <BotIcon
          state={botState}
          seed={parseBotWorkspaceId(workspaceId) ?? workspaceId}
          variant={avatar ?? undefined}
          className="size-5 shrink-0"
        />
      ) : mark ? (
        <span aria-hidden="true" className="flex size-5 shrink-0 items-center justify-center">
          <Mark of={mark} size="1.1rem" />
        </span>
      ) : (
        <BotIcon state={botState} seed={session.id} className="size-5 shrink-0" />
      )}
      <NavRowLabel className="min-w-0 flex-1 group-hover/nav-row:text-inherit">{title}</NavRowLabel>
    </NavRow>
  );
}

function AgentGroup({
  label,
  rows,
  ...navigation
}: Navigation & { label: string; rows: AgentRow[] }) {
  const [open, setOpen] = useState(true);
  const headingClass =
    label === "Needs you"
      ? "text-tone-red opacity-90"
      : label === "Working"
        ? "text-tone-amber opacity-90"
        : "opacity-70";
  return (
    <div className="shrink-0">
      <NavGroupHeading
        name={label}
        count={rows.length}
        collapsible={{ open, onToggle: () => setOpen(!open) }}
        className={cn("px-(--ui-row-inset)", headingClass)}
      />
      {open && rows.length > 0 ? (
        <NavList>
          {rows.map((row) => (
            <Fragment key={row.session.id}>{navigation.renderRow(row)}</Fragment>
          ))}
        </NavList>
      ) : null}
    </div>
  );
}

export function groupWorkspaceAgents<
  Catalog extends { items: readonly { id: string; name: string; archived?: boolean }[] },
  Card extends { sessions: readonly ResourceSession[] },
>(
  catalog: Catalog,
  cards: ReadonlyMap<string, Card>,
  bots: readonly BotRecord[] = [],
  botStatuses: ReadonlyMap<string, UnifiedSessionStatus> = new Map(),
) {
  const groups: Record<string, AgentRow[]> = { "Needs you": [], Working: [], Idle: [] };
  const seen = new Set<string>();
  for (const entry of catalog.items) {
    if (entry.archived) continue;
    for (const session of cards.get(entry.id)?.sessions ?? []) {
      if (!runsAgent(session) || seen.has(session.id)) continue;
      seen.add(session.id);
      const bucket = classifySessionStatus(session.state);
      const label =
        bucket === "needs_you" ? "Needs you" : bucket === "working" ? "Working" : "Idle";
      groups[label]!.push({ workspaceId: entry.id, name: entry.name, session });
    }
  }
  for (const bot of bots) {
    if (bot.archived || seen.has(bot.sessionId)) continue;
    seen.add(bot.sessionId);
    const bucket = botStatuses.get(bot.sessionId) ?? "idle";
    const label = bucket === "needs_you" ? "Needs you" : bucket === "working" ? "Working" : "Idle";
    const state = bucket === "needs_you" ? "blocked" : bucket === "working" ? "working" : "idle";
    groups[label]!.push({
      workspaceId: botWorkspaceId(bot.botId),
      name:
        bot.deviceName ||
        (bot.deviceId === "local" ? "Local" : (bot.deviceId ?? "Choose a device")),
      isBot: true,
      avatar: bot.avatar,
      session: {
        id: bot.sessionId,
        agent: bot.provider,
        label: bot.name,
        state,
        workspace: botWorkspaceId(bot.botId),
        folder: bot.locationOverride || "",
        binding: "bound",
      } as ResourceSession,
    });
  }
  return { groups, count: seen.size };
}

export function WorkspaceAgentGroups({
  groups,
  ...navigation
}: Navigation & { groups: Record<string, AgentRow[]> }) {
  return Object.entries(groups).map(([label, rows]) => (
    <AgentGroup key={label} label={label} rows={rows} {...navigation} />
  ));
}
