import { useCallback, useEffect, useMemo, useState } from "react";
import { BarChart3, RefreshCw, Trash2 } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IconButton,
  PaneLoading,
  SidewaysScroll,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { createBotJobsApi } from "@misty/agent-kit/bots/botJobsApi";
import type { BotDailyUsage, BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import { apiRequest } from "@api/client/request";
import { useBotsStore } from "@features/agents/sessions";
import {
  BOT_RESULTS_CHANGED_EVENT,
  readBotCustomMetrics,
  readBotDashboardTabs,
  readBotOutcomes,
  saveBotDashboardTabs,
  saveBotOutcomes,
  type BotCustomMetric,
  type BotDashboardTab,
  type BotOutcomeEntry,
} from "@features/agents/botResults";
import { errorText } from "@shared/lib/format";
import { BotDashboardTabForm, BotReviewAdjustmentForm } from "./BotResultsForms";
import { BotResultsMetrics } from "./BotResultsMetrics";
import { BotResultsTable } from "./BotResultsTable";
import { botResultsRows } from "./botResultsRows";

export function BotResultsDashboard({ embedded = false }: { embedded?: boolean }) {
  const botsById = useBotsStore((s) => s.botsById);
  const jobsApi = useMemo(() => createBotJobsApi(apiRequest), []);
  const bots = useMemo(() => Object.values(botsById).filter((b) => !b.archived), [botsById]);

  const [days, setDays] = useState<string>("30");
  const [jobsByBot, setJobsByBot] = useState<Record<string, BotJobRecord[]>>({});
  const [usageByBot, setUsageByBot] = useState<Record<string, BotDailyUsage[]>>({});
  const [loadingRuns, setLoadingRuns] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [outcomes, setOutcomes] = useState<BotOutcomeEntry[]>(() => readBotOutcomes());
  const [metrics, setMetrics] = useState<BotCustomMetric[]>(() => readBotCustomMetrics());
  const [tabs, setTabs] = useState<BotDashboardTab[]>(() => readBotDashboardTabs());
  const [activeTabId, setActiveTabId] = useState<string>(() => tabs[0]?.id ?? "all");

  const loadRealRuns = useCallback(async () => {
    if (bots.length === 0) {
      setJobsByBot({});
      setUsageByBot({});
      return;
    }
    setLoadingRuns(true);
    setLoadError(null);
    try {
      const results = await Promise.all(
        bots.map(async (bot) => {
          const [jobsRes, usageRes] = await Promise.allSettled([
            jobsApi.listJobs(bot.botId, { limit: 200 }),
            jobsApi.getDailyUsage(bot.botId),
          ]);
          return {
            botId: bot.botId,
            jobs: jobsRes.status === "fulfilled" ? jobsRes.value : [],
            usage: usageRes.status === "fulfilled" ? usageRes.value : [],
            failed: jobsRes.status === "rejected" ? jobsRes.reason : null,
          };
        }),
      );
      const nextJobs: Record<string, BotJobRecord[]> = {};
      const nextUsage: Record<string, BotDailyUsage[]> = {};
      let firstError: string | null = null;
      for (const item of results) {
        nextJobs[item.botId] = item.jobs;
        nextUsage[item.botId] = item.usage;
        if (item.failed && !firstError) firstError = errorText(item.failed);
      }
      setJobsByBot(nextJobs);
      setUsageByBot(nextUsage);
      if (firstError) setLoadError(firstError);
    } finally {
      setLoadingRuns(false);
    }
  }, [bots, jobsApi]);

  useEffect(() => {
    void loadRealRuns();
  }, [loadRealRuns]);

  useEffect(() => {
    const sync = () => {
      setOutcomes(readBotOutcomes());
      setMetrics(readBotCustomMetrics());
      setTabs(readBotDashboardTabs());
    };
    window.addEventListener(BOT_RESULTS_CHANGED_EVENT, sync);
    return () => window.removeEventListener(BOT_RESULTS_CHANGED_EVENT, sync);
  }, []);

  const activeTab = tabs.find((t) => t.id === activeTabId) ?? tabs[0]!;
  const cutoff = days === "all" ? 0 : Date.now() - Number(days) * 24 * 60 * 60 * 1000;

  const visibleBots = useMemo(() => {
    if (!activeTab || activeTab.botIds.length === 0) return bots;
    return bots.filter((b) => activeTab.botIds.includes(b.botId));
  }, [activeTab, bots]);

  const rows = useMemo(
    () => botResultsRows({ bots: visibleBots, jobsByBot, usageByBot, outcomes, cutoff }),
    [cutoff, jobsByBot, outcomes, usageByBot, visibleBots],
  );

  const totals = useMemo(
    () =>
      rows.reduce(
        (acc, r) => ({
          delivered: acc.delivered + r.delivered,
          revisions: acc.revisions + r.revisions,
          defects: acc.defects + r.defects,
          costUsd: acc.costUsd + r.costUsd,
        }),
        { delivered: 0, revisions: 0, defects: 0, costUsd: 0 },
      ),
    [rows],
  );

  const addOutcome = (entry: BotOutcomeEntry) => {
    const next = [entry, ...outcomes].slice(0, 500);
    setOutcomes(next);
    saveBotOutcomes(next);
  };

  const addTab = (tab: BotDashboardTab) => {
    const next = [...tabs, tab];
    setTabs(next);
    saveBotDashboardTabs(next);
    setActiveTabId(tab.id);
  };

  const removeTab = (id: string) => {
    if (id === "all") return;
    const next = tabs.filter((t) => t.id !== id);
    setTabs(next);
    saveBotDashboardTabs(next);
    if (activeTabId === id) setActiveTabId("all");
  };

  return (
    <div className={embedded ? "flex flex-col gap-5" : "flex flex-col gap-5 p-1"}>
      {/* Tabs + time window */}
      <div className="flex items-center justify-between gap-2">
        <SidewaysScroll fade className="flex-1 gap-1.5">
          {tabs.map((tab) => (
            <div key={tab.id} className="flex shrink-0 items-center gap-0.5">
              <Button
                size="sm"
                variant={tab.id === activeTabId ? "primary" : "secondary"}
                onClick={() => setActiveTabId(tab.id)}
              >
                {tab.name}
              </Button>
              {tab.id !== "all" ? (
                <IconButton
                  size="sm"
                  label={`Remove tab ${tab.name}`}
                  onClick={() => removeTab(tab.id)}
                >
                  <Trash2 />
                </IconButton>
              ) : null}
            </div>
          ))}
        </SidewaysScroll>
        <div className="flex shrink-0 items-center gap-2">
          <ChoiceGroup
            label="Time range"
            size="sm"
            value={days}
            onChange={setDays}
            options={[
              { value: "7", label: "7d" },
              { value: "30", label: "30d" },
              { value: "90", label: "90d" },
              { value: "all", label: "All" },
            ]}
          />
          <Button
            size="sm"
            variant="quiet"
            icon={RefreshCw}
            disabled={loadingRuns}
            onClick={() => void loadRealRuns()}
          >
            Refresh
          </Button>
        </div>
      </div>

      {loadError ? (
        <Text size="caption" tone="danger" role="alert" wrap>
          Could not load all Bot job history: {loadError}
        </Text>
      ) : null}

      {loadingRuns && Object.keys(jobsByBot).length === 0 ? (
        <PaneLoading label="Loading Bot job runs" inline />
      ) : null}

      {/* Headline KPIs */}
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <Surface tone="faint" radius="lg" className="flex flex-col gap-1 p-3.5">
          <Text size="caption" tone="muted">
            Work delivered
          </Text>
          <Text size="title" className="tabular-nums">
            {totals.delivered}
          </Text>
        </Surface>
        <Surface tone="faint" radius="lg" className="flex flex-col gap-1 p-3.5">
          <Text size="caption" tone="muted">
            Revisions
          </Text>
          <Text size="title" className="tabular-nums">
            {totals.revisions}
          </Text>
        </Surface>
        <Surface tone="faint" radius="lg" className="flex flex-col gap-1 p-3.5">
          <Text size="caption" tone="muted">
            Defects
          </Text>
          <Text size="title" className="tabular-nums">
            {totals.defects}
          </Text>
        </Surface>
        <Surface tone="faint" radius="lg" className="flex flex-col gap-1 p-3.5">
          <Text size="caption" tone="muted">
            Total cost
          </Text>
          <Text size="title" className="tabular-nums">
            ${totals.costUsd.toFixed(2)}
          </Text>
        </Surface>
      </div>

      <BotResultsMetrics metrics={metrics} totals={totals} onChange={setMetrics} />

      {rows.length === 0 ? (
        <EmptyState
          icon={BarChart3}
          title="No Bots yet"
          line="Create a Bot to track delivered work, revisions, defects, and cost from real Bot runs."
        />
      ) : (
        <BotResultsTable rows={rows} />
      )}

      {bots.length > 0 ? (
        <div className="grid gap-4 border-t border-[var(--workbench-divider)] pt-3 sm:grid-cols-2">
          <BotReviewAdjustmentForm bots={bots} onAdd={addOutcome} />
          <BotDashboardTabForm bots={bots} onAdd={addTab} />
        </div>
      ) : null}
    </div>
  );
}

export function BotResultsDashboardDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="xl" layout="scroll">
        <DialogHeader>
          <DialogTitle>Bot results dashboard</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <BotResultsDashboard />
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
