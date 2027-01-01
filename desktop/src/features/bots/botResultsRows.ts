import type { BotDailyUsage, BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import type { BotMetricFormula, BotOutcomeEntry } from "@features/agents/botResults";
import type { StoredBotRecord } from "@features/agents/sessions";

export interface BotResultsTotals {
  delivered: number;
  revisions: number;
  defects: number;
  costUsd: number;
}

export interface BotResultsRow extends BotResultsTotals {
  bot: StoredBotRecord;
  runCount: number;
}

export function computeCustomMetric(formula: BotMetricFormula, totals: BotResultsTotals): string {
  if (totals.delivered === 0) return "—";
  switch (formula) {
    case "defects_per_delivery":
      return (totals.defects / totals.delivered).toFixed(2);
    case "cost_per_delivery":
      return `$${(totals.costUsd / totals.delivered).toFixed(2)}`;
    case "revisions_per_delivery":
      return (totals.revisions / totals.delivered).toFixed(2);
    case "clean_rate": {
      const clean = Math.max(0, totals.delivered - totals.defects);
      return `${Math.round((clean / totals.delivered) * 100)}%`;
    }
  }
}

function parseTimestampMs(raw: string | null | undefined): number {
  if (!raw) return 0;
  const parsed = Date.parse(raw);
  return Number.isFinite(parsed) ? parsed : 0;
}

function parseDayKeyMs(dayKey: string): number {
  const parsed = Date.parse(`${dayKey}T12:00:00Z`);
  return Number.isFinite(parsed) ? parsed : 0;
}

/** What each Bot delivered since `cutoff`, from its recorded jobs and the person's own adjustments. */
export function botResultsRows({
  bots,
  jobsByBot,
  usageByBot,
  outcomes,
  cutoff,
}: {
  bots: readonly StoredBotRecord[];
  jobsByBot: Record<string, BotJobRecord[]>;
  usageByBot: Record<string, BotDailyUsage[]>;
  outcomes: readonly BotOutcomeEntry[];
  cutoff: number;
}): BotResultsRow[] {
  return bots.map((bot) => {
    const botJobs = (jobsByBot[bot.botId] ?? []).filter((job) => {
      const at = parseTimestampMs(job.finished_at ?? job.updated_at ?? job.created_at);
      return at === 0 || at >= cutoff;
    });
    const botUsage = (usageByBot[bot.botId] ?? []).filter(
      (u) => parseDayKeyMs(u.day_key) >= cutoff,
    );

    let runDelivered = 0;
    let runRevisions = 0;
    let runDefects = 0;
    let jobCostCents = 0;

    for (const job of botJobs) {
      if (job.state === "completed") {
        runDelivered += 1;
      }
      runRevisions += Math.max(0, job.stuck_turns ?? 0);
      if (job.state === "stuck" || job.state === "interrupted") {
        runRevisions += 1;
      }
      const failedFacts = (job.recorded_facts ?? []).filter(
        (f) => (f.kind === "test" || f.kind === "command") && f.passed === false,
      ).length;
      if (job.state === "failed" || Boolean(job.report?.proof_mismatch) || failedFacts > 0) {
        runDefects += Math.max(1, failedFacts);
      }
      const cents =
        typeof job.cost_cents === "number" && job.cost_cents > 0
          ? job.cost_cents
          : (job.report?.cost_cents ?? 0);
      jobCostCents += Math.max(0, cents);
    }

    const usageCostCents = botUsage.reduce((acc, u) => acc + Math.max(0, u.cost_cents ?? 0), 0);
    const realCostUsd = Math.max(jobCostCents, usageCostCents) / 100;

    const ownOutcomes = outcomes.filter((o) => o.botId === bot.botId && o.recordedAt >= cutoff);
    const delivered = runDelivered + ownOutcomes.reduce((acc, o) => acc + o.delivered, 0);
    const revisions = runRevisions + ownOutcomes.reduce((acc, o) => acc + o.revisions, 0);
    const defects = runDefects + ownOutcomes.reduce((acc, o) => acc + o.defects, 0);
    const costUsd = realCostUsd + ownOutcomes.reduce((acc, o) => acc + o.costUsd, 0);
    return { bot, delivered, revisions, defects, costUsd, runCount: botJobs.length };
  });
}
