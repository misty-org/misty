import {
  ArrowDownUp,
  Brain,
  Coins,
  DatabaseZap,
  FoldVertical,
  Gauge,
  Layers,
  RefreshCw,
  Timer,
  type LucideIcon,
} from "lucide-react";
import {
  AgentLogo,
  ActionBar,
  ActivityRow,
  ActivitySection,
  ContextUsage,
  type ContextUsageTone,
  iconBarItem,
  Meter,
  OverflowFadeText,
  Spinner,
} from "@misty-ui/desktop";
import type { AgentProfile } from "@shared/schemas";
import { mistyEngine } from "@misty/agent-kit/engines/engineModels";
import { useEnginesList } from "@features/agents/engines/enginesApi";
import { useChatChoices } from "@features/agents/conversations/composer/controls/composerChoices";
import { effortLabel } from "@misty/agent-kit/engines/engineModels";
import { helperEnded } from "@misty/agent-kit/turns/turnItems";
import { useChatUsage, useContextBreakdown, useLatestTurn } from "./chatSession";
import { limitName, useEngineLimits } from "./engineLimits";
import { formatTokens, usageFacts } from "@misty/agent-kit/conversation/chatUsage";
import { useOverviewRead } from "./OverviewReads";
import { openMemory } from "./sidePanelStore";

const usageIcons: Record<string, LucideIcon> = {
  tokens: ArrowDownUp,
  cost: Coins,
  cache: DatabaseZap,
};

/** What the chat has used so far, one row a fact. */
function SpentRows() {
  return usageFacts(useChatUsage()).map((fact) => (
    <ActivityRow key={fact.id} icon={usageIcons[fact.id]} label={fact.label} value={fact.value} />
  ));
}

/** What is left of the plan the agent runs on, one row a limit. */
function PlanRows({
  engine,
  hostId,
  meters = false,
}: {
  engine: string;
  hostId?: string;
  /** Draws a bar under each limit, with a refresh of its own: a popup has no bar to hold one. */
  meters?: boolean;
}) {
  const { plans, busy, supported, refresh } = useEngineLimits(engine, hostId);
  useOverviewRead(refresh);
  if (!plans.length)
    return engine && (meters || !supported) ? (
      <ActivityRow
        icon={meters ? undefined : Timer}
        label={meters ? "Plan limits" : "Usage"}
        value={busy ? <Spinner label="Checking plan limits" size="sm" /> : "Not reported"}
      />
    ) : null;
  return plans.map((plan, index) => (
    <ActivityRow
      key={`${plan.kind}:${plan.label ?? index}`}
      icon={meters ? undefined : Timer}
      label={limitName(plan)}
      value={
        <span className="flex items-center gap-1">
          {Math.round(plan.usedPercent)}%
          {index || !supported || !meters ? null : (
            <ActionBar
              label="Usage actions"
              size="sm"
              width="content"
              items={[
                iconBarItem({
                  id: "refresh",
                  icon: RefreshCw,
                  label: "Refresh usage",
                  size: "sm",
                  priority: 1,
                  loading: busy,
                  onSelect: refresh,
                }),
              ]}
            />
          )}
        </span>
      }
    >
      {meters ? <Meter label={`${limitName(plan)} used`} share={plan.usedPercent / 100} /> : null}
    </ActivityRow>
  ));
}

/**
 * The composer's usage popup: how full the context is and what is left of the plan, a line and a
 * bar each. What fills the context and what the chat spent are in Overview.
 */
export function UsageGlance({
  used = 0,
  window = 0,
  engine,
  hostId,
}: {
  used?: number;
  window?: number;
  engine: string;
  hostId?: string;
}) {
  const share = window ? Math.min(1, used / window) : 0;
  return (
    <>
      <ActivityRow
        label="Context"
        value={
          window ? `${Math.round(share * 100)}% of ${formatTokens(window)}` : formatTokens(used)
        }
      >
        {window ? <Meter label="Context used" share={share} /> : null}
      </ActivityRow>
      <PlanRows engine={engine} hostId={hostId} meters />
    </>
  );
}

export function SessionSection({
  conversationId,
  agent,
}: {
  conversationId: string;
  agent: AgentProfile;
}) {
  const engines = useEnginesList().data;
  const engineId = agent.engine || mistyEngine;
  const outside = engineId !== mistyEngine;
  const engineName = outside
    ? (engines?.find((item) => item.id === engineId)?.name ?? engineId)
    : "Misty";
  const turn = useLatestTurn();
  const choices = useChatChoices(conversationId);
  const model = turn?.model || choices.model;
  const helpers = turn?.helpers.filter((helper) => !helperEnded(helper.state)).length ?? 0;
  return (
    <ActivitySection
      title="Session"
      subject={
        <span className="flex min-w-0 items-center gap-1.5">
          {agent.engine ? <AgentLogo agent={agent.engine} size="1em" /> : null}
          <OverflowFadeText>{model || engineName}</OverflowFadeText>
        </span>
      }
    >
      {agent.system_managed ? null : (
        <ActivityRow icon={Brain} label="Memory" onOpen={openMemory} />
      )}
      <SpentRows />
      {turn?.effort ? (
        <ActivityRow icon={Gauge} label="Effort" value={effortLabel(turn.effort)} />
      ) : null}
      {helpers ? (
        <ActivityRow
          icon={Layers}
          label="Helpers"
          value={helpers === 1 ? "1 working" : `${helpers} working`}
        />
      ) : null}
      <PlanRows engine={outside ? engineId : ""} />
    </ActivitySection>
  );
}

const partTones: ContextUsageTone[] = ["blue", "orange", "cyan", "purple", "pink"];

export function ContextSection({
  conversationId,
  agent,
}: {
  conversationId: string;
  agent: AgentProfile;
}) {
  const usage = useChatUsage();
  const breakdown = useContextBreakdown(conversationId, agent.engine || "", usage.replies);
  const used = breakdown?.used || usage.used;
  const window = breakdown?.window || usage.window;
  if (!used) return <ActivitySection title="Context" subject="Nothing sent yet" />;
  if (!window) return <ActivitySection title="Context" subject={`${formatTokens(used)} used`} />;
  const parts = (breakdown?.categories ?? [])
    .filter((category) => category.kind === "used" && category.tokens > 0)
    .map((category, index) => ({
      id: category.name,
      label:
        category.name === "System prompt"
          ? "Prompt"
          : category.name === "System tools"
            ? "Tools"
            : category.name,
      tokens: category.tokens,
      tone: partTones[index] ?? ("grey" as const),
    }));
  return (
    <ActivitySection title="Context">
      <ContextUsage used={used} window={window} parts={parts} format={formatTokens} />
      {breakdown?.autoCompactAt ? (
        <ActivityRow
          icon={FoldVertical}
          label="Compaction"
          value={formatTokens(breakdown.autoCompactAt)}
        />
      ) : null}
    </ActivitySection>
  );
}
