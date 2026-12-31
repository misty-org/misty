import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import { CalendarDays } from "lucide-react";
import { Button, UsageDashboard, type UsageDisplay, type UsageProvider } from "@misty-ui/desktop";
import { UsageHeatmapDialog } from "./UsageHeatmapAndExport";
import { setBrowserWebviewsSuspended, useSpaceWindowStore } from "@/features/app-windows";
import {
  initialHistoryOptions,
  readRunUsage,
  summarizeRunUsage,
  type HistoryResult,
  type HistoryScope,
} from "@/features/engine-config/usage";
import { registerShortcutSurface } from "@/features/shortcuts";
import { usageMetrics, usagePeriods } from "@/shared/shortcuts/pickerCommands";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { usageOwner, usagePreferences as preferences } from "./usagePreferences";

interface Props {
  providers: UsageProvider[];
  display: UsageDisplay;
  busy: boolean;
  error?: string;
  onClose: () => void;
  refreshLimits: () => void;
}

function ScopedDashboard({
  owner,
  scope,
  providers,
  display,
  busy,
  error,
  onClose,
  refreshLimits,
}: Props & { owner: string; scope: HistoryScope }) {
  const options = preferences.useEntry(owner) ?? initialHistoryOptions;
  const [data, setData] = useState<HistoryResult & { at: Date }>();
  const [failed, setFailed] = useState(false);
  const [loading, setLoading] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const [heatmapOpen, setHeatmapOpen] = useState(false);
  const { account, profile, spaceId } = scope;
  const history = options.metric !== "limits";
  const needSamples = history || heatmapOpen;

  useEffect(() => {
    if (!needSamples) return;
    let current = true;
    setLoading(true);
    setFailed(false);
    void readRunUsage({ account, profile, spaceId }).then(
      (result) => {
        if (!current) return;
        setData({ ...result, at: new Date() });
        setLoading(false);
      },
      () => {
        if (!current) return;
        setData(undefined);
        setFailed(true);
        setLoading(false);
      },
    );
    return () => {
      current = false;
    };
  }, [account, profile, spaceId, needSamples, refresh]);

  const taggedSamples = useMemo(
    () => (data?.samples ?? []).map((sample) => ({ ...sample, hostId: "local" })),
    [data?.samples],
  );

  const report = useMemo(
    () => (history && data ? summarizeRunUsage(data.samples, options, data.at) : undefined),
    [data, options, history],
  );

  return (
    <>
      <UsageDashboard
        shortcutRef={(root) => {
          if (!root) return;
          // A portal can keep the same mounted ref while its controls update.
          const current = () => preferences.get(owner) ?? initialHistoryOptions;
          const actions = new Map<string, () => void>([["usage.open", onClose]]);
          for (const [metric] of usageMetrics)
            actions.set("usage." + metric, () => preferences.set(owner, { ...current(), metric }));
          for (const [key, windowDays] of usagePeriods)
            actions.set("usage.period." + key, () => {
              const value = current();
              if (value.metric !== "limits") preferences.set(owner, { ...value, windowDays });
            });
          return registerShortcutSurface(root, { scope: "tool:usage", actions });
        }}
        providers={providers}
        display={display}
        busy={history ? loading : busy}
        error={
          history
            ? failed
              ? "Could not load local usage. Refresh to try again."
              : undefined
            : error
        }
        options={options}
        onChange={(next) => preferences.set(owner, next)}
        onClose={onClose}
        onRefresh={history ? () => setRefresh((n) => n + 1) : refreshLimits}
        truncated={data?.truncated}
        report={report}
      />
      <div className="fixed right-4 bottom-4 z-[70]">
        <Button
          size="sm"
          variant="secondary"
          icon={CalendarDays}
          onClick={() => setHeatmapOpen(true)}
        >
          Year heatmap &amp; PNG
        </Button>
      </div>
      <UsageHeatmapDialog
        open={heatmapOpen}
        samples={taggedSamples}
        loading={loading}
        onClose={() => setHeatmapOpen(false)}
      />
    </>
  );
}

export function RunUsageDashboard(props: Props) {
  const { account, profile } = useNavigationOwner();
  const spaceId = useSpaceWindowStore((state) => state.identity.spaceId) ?? null;
  const owner = usageOwner(account, profile, spaceId);
  useLayoutEffect(() => {
    setBrowserWebviewsSuspended(true, "usage-dashboard");
    return () => setBrowserWebviewsSuspended(false, "usage-dashboard");
  }, []);
  return (
    <ScopedDashboard {...props} scope={{ account, profile, spaceId }} key={owner} owner={owner} />
  );
}
