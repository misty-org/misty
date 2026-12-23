import type { ProviderLimits } from "@misty/work/usage/provider_usage";
import { packReport, type UsageRequests } from "@misty/work/usage/usage_requests";
import { useProfileWindowStore, useSpaceWindowStore } from "@/features/app-windows";
import {
  cachedUsageLimits,
  checkCliUsage,
  initialHistoryOptions,
  readRunUsage,
  summarizeRunUsage,
  usageLimits,
} from "@/features/engine-config/usage";
import { usageOwner, usagePreferences } from "@/desktop/shell/DesktopLayout/usage_preferences";
import type { Owner } from "./open_workspace";

/** What the owner's other devices can read about the agents' limits here and what the runs used. */
export const usageAnswers: {
  [Op in keyof UsageRequests]: (
    owner: Owner,
    args: UsageRequests[Op]["args"],
  ) => Promise<UsageRequests[Op]["answer"]>;
} = {
  "usage.limits": async (_owner, { refresh, check }) => {
    const [checked, live] = await Promise.all([
      check && checkCliUsage(check, true),
      refresh ? usageLimits({ providers: ["claude", "codex"], refresh: true }) : undefined,
    ]);
    const newer = new Map<string, ProviderLimits>(
      [...(live?.providers ?? []), ...(checked ? [checked] : [])].map((row) => [row.id, row]),
    );
    const { providers } = await cachedUsageLimits();
    return { providers: providers.map((row) => newer.get(row.id) ?? row) };
  },
  "usage.history": async ({ account }, { days }) => {
    const profile = useProfileWindowStore.getState().profile.id;
    const spaceId = useSpaceWindowStore.getState().identity.spaceId ?? null;
    // Prices the owner set on this computer count here too.
    const { overrides } =
      usagePreferences.get(usageOwner(account, profile, spaceId)) ?? initialHistoryOptions;
    const { samples, truncated } = await readRunUsage({ account, profile, spaceId }, true);
    const report = summarizeRunUsage(
      samples,
      { metric: "tokens", windowDays: days, hiddenProviders: [], overrides },
      new Date(),
    );
    return { report: packReport(report), truncated };
  },
};
