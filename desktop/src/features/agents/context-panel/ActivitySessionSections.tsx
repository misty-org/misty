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
import { useCallback, useEffect, useState } from "react";
import {
  ActionBar,
  ActivityRow,
  ActivitySection,
  ContextUsage,
  type ContextUsageTone,
  iconBarItem,
  Mark,
  OverflowFadeText,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { mistyEngine } from "@misty/work/engines/engine_models";
import { useEnginesList } from "@/features/agents/engines/engines_api";
import { useChatChoices } from "@/features/agents/conversations/composer/controls/composer_choices";
import { effortLabel } from "@misty/work/engines/engine_models";
import { helperEnded } from "@misty/work/turns/turn_items";
import { usageLimits, windowLength, type LimitWindow } from "@/features/engine-config/usage";
import {
  mergeLimitWindows,
  useChatUsage,
  useContextBreakdown,
  useLatestTurn,
  useLatestTurnLimits,
} from "./chat_session";
import { formatTokens, usageFacts } from "@misty/work/conversation/chat_usage";
import { useChatDialog } from "./side_panel_store";

const MIN_SPIN_MS = 600;

function useEngineLimits(engine: string) {
  const supported = engine === "claude" || engine === "codex";
  const [windows, setWindows] = useState<LimitWindow[]>([]);
  const [busy, setBusy] = useState(false);
  const load = useCallback(
    async (refresh: boolean) => {
      if (!supported) return;
      setBusy(true);
      try {
        const [result] = await Promise.all([
          usageLimits({ providers: [engine as "claude" | "codex"], refresh }),
          refresh ? new Promise((done) => setTimeout(done, MIN_SPIN_MS)) : null,
        ]);
        const provider = result.providers.find((item) => item.id === engine);
        setWindows(provider?.status === "ok" ? provider.windows : []);
      } catch {
        setWindows([]);
      } finally {
        setBusy(false);
      }
    },
    [engine, supported],
  );
  useEffect(() => {
    setWindows([]);
    void load(false);
  }, [load]);
  return { windows, busy, refresh: () => void load(true) };
}

function windowName(window: LimitWindow): string {
  if (window.label) return window.label;
  if (window.kind === "weekly") return "Weekly";
  if (window.windowSeconds) return windowLength(window.windowSeconds);
  return "Plan";
}

const usageIcons: Record<string, LucideIcon> = {
  tokens: ArrowDownUp,
  cost: Coins,
  cache: DatabaseZap,
};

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
  const usage = useChatUsage();
  const limits = useEngineLimits(outside ? engineId : "");
  const liveLimits = useLatestTurnLimits();
  const reportsLimits = engineId === "claude" || engineId === "codex" || liveLimits.length > 0;
  const model = turn?.model || choices.model;
  const helpers = turn?.helpers.filter((helper) => !helperEnded(helper.state)).length ?? 0;
  const plans = mergeLimitWindows(limits.windows, liveLimits).sort(
    (a, b) => Number(b.kind === "session") - Number(a.kind === "session"),
  );
  return (
    <ActivitySection
      title="Session"
      subject={
        <span className="flex min-w-0 items-center gap-1.5">
          {agent.engine ? <Mark of={`engine:${agent.engine}`} size="1em" /> : null}
          <OverflowFadeText>{model || engineName}</OverflowFadeText>
        </span>
      }
    >
      {agent.system_managed ? null : (
        <ActivityRow
          icon={Brain}
          label="Memory"
          onOpen={() => useChatDialog.getState().show({ kind: "memory" })}
        />
      )}
      {usageFacts(usage).map((fact) => (
        <ActivityRow
          key={fact.id}
          icon={usageIcons[fact.id]}
          label={fact.label}
          value={fact.value}
        />
      ))}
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
      {outside && !reportsLimits ? (
        <ActivityRow icon={Timer} label="Usage" value="Not reported" />
      ) : null}
      {plans.map((plan, index) => (
        <ActivityRow
          key={`${plan.kind}:${plan.label ?? index}`}
          icon={Timer}
          label={windowName(plan)}
          value={
            <span className="flex items-center gap-1">
              {Math.round(plan.usedPercent)}%
              {index ? null : (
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
                      loading: limits.busy,
                      onSelect: limits.refresh,
                    }),
                  ]}
                />
              )}
            </span>
          }
        />
      ))}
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
