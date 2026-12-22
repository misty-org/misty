import {
  ArrowDownUp,
  Brain,
  Coins,
  DatabaseZap,
  FoldVertical,
  Gauge,
  Layers,
  Plug,
  RefreshCw,
  ScrollText,
  Settings,
  Timer,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  ActionBar,
  ActivityMore,
  ActivityRow,
  ActivitySection,
  ContextUsage,
  type ContextUsageTone,
  IconButton,
  LetterTile,
  MenuItem,
  iconBarItem,
  Mark,
  OverflowFadeText,
  notify,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import { mistyEngine, useEnginesList } from "@/features/agents/engines/engines_api";
import { useChatChoices } from "@/features/agents/conversations/composer/controls/composer_choices";
import { effortLabel } from "@/features/agents/conversations/composer/controls/engine_options";
import { kitItemName, useComputerKit } from "@/features/agents/kit/agent_kit";
import { helperEnded } from "@/features/agents/turns/turn_items";
import { usageLimits, windowLength, type LimitWindow } from "@/features/engine-config/usage";
import {
  mergeLimitWindows,
  useChatUsage,
  useContextBreakdown,
  useLatestTurn,
  useLatestTurnLimits,
} from "./chat_session";
import { formatCost } from "./chat_usage";
import { formatTokens } from "@/features/agents/conversations/view/meta/format";
import { useChatDialog } from "./side_panel_store";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import { workspaceMemoryAPI } from "@/features/agents/memory/workspace_memory_api";
import { useEnvironmentStore } from "@/features/environment";
import { hasTauriInternals } from "@/shared/platform/tauri";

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

function SessionMemoryRow({ conversationId }: { conversationId: string }) {
  const { folder } = useChatFolder(conversationId);
  const [count, setCount] = useState<number | null>(null);
  const sessionOverride = useEnvironmentStore((s) => s.sessionOverrides[conversationId]);
  const patchSessionOverride = useEnvironmentStore((s) => s.patchSessionOverride);
  const gitTracked = sessionOverride?.spec.workspaceMemoryGitTracked ?? false;
  useEffect(() => {
    let active = true;
    if (!folder || !hasTauriInternals()) return;
    void workspaceMemoryAPI
      .list(folder)
      .then((files) => {
        if (active) setCount(files.length);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [folder]);
  const toggleGitTracking = () => {
    if (!folder) return;
    const next = !gitTracked;
    patchSessionOverride(conversationId, { workspaceMemoryGitTracked: next });
    void workspaceMemoryAPI
      .setGitTracking(folder, next)
      .then(() =>
        notify({
          message: next
            ? "Memory is now tracked in Git."
            : "Memory is now local-only (.git/info/exclude).",
        }),
      )
      .catch(() => {});
  };
  return (
    <ActivityRow
      icon={Brain}
      label="Memory"
      value={count && count > 0 ? String(count) : undefined}
      onOpen={() => useChatDialog.getState().show({ kind: "memory" })}
      menuLabel={folder ? "Memory actions" : undefined}
      menu={
        folder ? (
          <MenuItem
            label={gitTracked ? "Keep local only" : "Track in Git"}
            onSelect={toggleGitTracking}
          />
        ) : undefined
      }
    />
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
  const turn = useLatestTurn(conversationId);
  const choices = useChatChoices(conversationId);
  const usage = useChatUsage(conversationId);
  const limits = useEngineLimits(outside ? engineId : "");
  const liveLimits = useLatestTurnLimits(conversationId);
  const reportsLimits = engineId === "claude" || engineId === "codex" || liveLimits.length > 0;
  const model = turn?.model || choices.model;
  const helpers = turn?.helpers.filter((helper) => !helperEnded(helper.state)).length ?? 0;
  const plans = mergeLimitWindows(limits.windows, liveLimits).sort(
    (a, b) => Number(b.kind === "session") - Number(a.kind === "session"),
  );
  const memory = !agent.system_managed;
  const settings = () => requestAgentSettings(agent.id);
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
      <ActivityRow icon={ScrollText} label="Instructions" onOpen={settings} />
      {memory ? <SessionMemoryRow conversationId={conversationId} /> : null}
      {usage.replies ? (
        <ActivityRow
          icon={ArrowDownUp}
          label="Tokens"
          value={`${formatTokens(usage.totalIn)} in, ${formatTokens(usage.totalOut)} out`}
        />
      ) : null}
      {usage.costUsd === undefined ? null : (
        <ActivityRow icon={Coins} label="Cost" value={formatCost(usage.costUsd)} />
      )}
      {usage.cacheHit === undefined ? null : (
        <ActivityRow
          icon={DatabaseZap}
          label="Cache"
          value={`${Math.round(usage.cacheHit * 100)}%`}
        />
      )}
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

const MOST_CONNECTORS = 3;

export function ConnectorsSection({ agent }: { agent: AgentProfile }) {
  const here = useComputerKit();
  const [all, setAll] = useState(false);
  const chosen = agent.connectors ?? [];
  const choose = () => useChatDialog.getState().show({ kind: "connectors" });
  const shown = all ? chosen : chosen.slice(0, MOST_CONNECTORS);
  return (
    <ActivitySection
      title="Connectors"
      end={
        <IconButton label="Choose connectors" onClick={choose}>
          <Settings />
        </IconButton>
      }
    >
      {chosen.length ? null : <ActivityRow icon={Plug} label="Add connectors" onOpen={choose} />}
      {shown.map((id) => {
        const name = kitItemName("connectors", id, here);
        const present = Boolean(here?.connectors.some((item) => item.id === id));
        return (
          <ActivityRow
            key={id}
            leading={<LetterTile name={name} size="glyph" />}
            label={name}
            action={here && !present ? { label: "Sign in", onSelect: choose } : undefined}
          />
        );
      })}
      {chosen.length > MOST_CONNECTORS ? (
        <ActivityMore
          label={all ? "Show less" : "Show more"}
          expanded={all}
          onSelect={() => setAll((value) => !value)}
        />
      ) : null}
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
  const usage = useChatUsage(conversationId);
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
