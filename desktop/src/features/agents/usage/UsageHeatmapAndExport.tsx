import { useEffect, useMemo, useState } from "react";
import { CalendarDays, Download } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  OptionSelect,
  PaneLoading,
  Surface,
  Text,
  Tooltip,
  notify,
} from "@misty-ui/desktop";
import { askApp } from "@misty/agent-kit/host/appRequests";
import type { PackedUsageReport } from "@misty/agent-kit/usage/usageRequests";
import type { UsageSample } from "@features/agents/engine-config/usage";
import { computerDevicesOf, useHostsStore } from "@features/account/remoteDevices";
import { useCurrentDeviceId } from "@features/account/remoteDevices";

export type TaggedUsageSample = UsageSample & { hostId?: string };

function dayKey(ts: number): string {
  const d = new Date(ts);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function sampleTokens(s: UsageSample): number {
  return (
    (s.input || 0) + (s.output || 0) + (s.reasoning || 0) + (s.cacheRead || 0) + (s.cacheWrite || 0)
  );
}

function reportToTaggedSamples(hostId: string, report: PackedUsageReport): TaggedUsageSample[] {
  const modelsByProvider = new Map<string, string[]>();
  for (const model of report.totals?.models ?? []) {
    if (!model.provider || !model.model) continue;
    const list = modelsByProvider.get(model.provider) ?? [];
    if (!list.includes(model.model)) list.push(model.model);
    modelsByProvider.set(model.provider, list);
  }
  const out: TaggedUsageSample[] = [];
  for (const [period, providers] of report.byPeriod ?? []) {
    const parsedTs = Date.parse(period.length === 10 ? `${period}T12:00:00` : period);
    const timestampMs = Number.isFinite(parsedTs) ? parsedTs : Date.now();
    for (const [provider, totalTokens, costUsd] of providers) {
      if (totalTokens <= 0 && costUsd <= 0) continue;
      const providerModels = modelsByProvider.get(provider);
      const model = providerModels && providerModels.length === 1 ? providerModels[0]! : provider;
      out.push({
        timestampMs,
        provider,
        model,
        input: totalTokens,
        output: 0,
        reasoning: 0,
        cacheRead: 0,
        cacheWrite: 0,
        costUsd: Number.isFinite(costUsd) ? costUsd : null,
        hostId,
      });
    }
  }
  return out;
}

export function UsageHeatmapDialog({
  open,
  samples,
  loading = false,
  onClose,
}: {
  open: boolean;
  samples: readonly TaggedUsageSample[];
  loading?: boolean;
  onClose(): void;
}) {
  const devices = useHostsStore((s) => s.devices);
  const currentDeviceId = useCurrentDeviceId();
  const computers = useMemo(
    () => computerDevicesOf(devices).filter((c) => c.id !== currentDeviceId && !c.revoked_at),
    [currentDeviceId, devices],
  );
  const [hostFilter, setHostFilter] = useState("all");
  const [harnessFilter, setHarnessFilter] = useState("all");
  const [modelFilter, setModelFilter] = useState("all");
  const [remoteSamplesByHost, setRemoteSamplesByHost] = useState<
    Record<string, TaggedUsageSample[]>
  >({});
  const [remoteLoading, setRemoteLoading] = useState(false);
  const [remoteNotice, setRemoteNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!open || hostFilter === "local") {
      setRemoteLoading(false);
      setRemoteNotice(null);
      return;
    }
    const targets =
      hostFilter === "all"
        ? computers.filter((c) => Boolean(c.host_online ?? c.online) && c.remote_control !== false)
        : computers.filter((c) => c.id === hostFilter);

    if (targets.length === 0) {
      setRemoteLoading(false);
      setRemoteNotice(null);
      return;
    }

    if (hostFilter !== "all") {
      const target = targets[0]!;
      const online =
        Boolean(target.host_online ?? target.online) && target.remote_control !== false;
      if (!online) {
        setRemoteLoading(false);
        setRemoteNotice(`${target.name || target.platform} is offline.`);
        return;
      }
    }

    let live = true;
    setRemoteLoading(true);
    setRemoteNotice(null);
    void Promise.all(
      targets.map(async (computer) => {
        try {
          const answer = await askApp(computer.id, "usage.history", { days: 90 });
          return {
            id: computer.id,
            samples: reportToTaggedSamples(computer.id, answer.report),
            failed: false,
          };
        } catch {
          return { id: computer.id, samples: [] as TaggedUsageSample[], failed: true };
        }
      }),
    ).then((results) => {
      if (!live) return;
      setRemoteSamplesByHost((prev) => {
        const next = { ...prev };
        for (const item of results) {
          if (!item.failed) next[item.id] = item.samples;
        }
        return next;
      });
      if (hostFilter !== "all" && results[0]?.failed) {
        const target = targets[0]!;
        setRemoteNotice(`Couldn't load usage from ${target.name || target.platform}.`);
      }
      setRemoteLoading(false);
    });

    return () => {
      live = false;
    };
  }, [computers, hostFilter, open]);

  const combinedSamples = useMemo<TaggedUsageSample[]>(() => {
    const localTagged = samples.map((s) => (s.hostId ? s : { ...s, hostId: "local" }));
    const remoteAll = Object.values(remoteSamplesByHost).flat();
    return [...localTagged, ...remoteAll];
  }, [remoteSamplesByHost, samples]);

  const hostScopedSamples = useMemo(() => {
    if (hostFilter === "all") return combinedSamples;
    return combinedSamples.filter((s) => (s.hostId ?? "local") === hostFilter);
  }, [combinedSamples, hostFilter]);

  const harnesses = useMemo(
    () => [...new Set(hostScopedSamples.map((s) => s.provider).filter(Boolean))].sort(),
    [hostScopedSamples],
  );
  const models = useMemo(
    () => [...new Set(hostScopedSamples.map((s) => s.model).filter(Boolean))].sort(),
    [hostScopedSamples],
  );

  const filtered = useMemo(
    () =>
      hostScopedSamples.filter((s) => {
        if (harnessFilter !== "all" && s.provider !== harnessFilter) return false;
        if (modelFilter !== "all" && s.model !== modelFilter) return false;
        return true;
      }),
    [harnessFilter, hostScopedSamples, modelFilter],
  );

  const { cells, maxTokens, totalTokens, totalCost, totalRuns, byModel } = useMemo(() => {
    const map = new Map<string, { runs: number; tokens: number; cost: number }>();
    const modelMap = new Map<string, { tokens: number; cost: number; runs: number }>();
    let tTokens = 0;
    let tCost = 0;
    for (const s of filtered) {
      const k = dayKey(s.timestampMs);
      const tok = sampleTokens(s);
      const cost = s.costUsd ?? 0;
      const cur = map.get(k) ?? { runs: 0, tokens: 0, cost: 0 };
      cur.runs += 1;
      cur.tokens += tok;
      cur.cost += cost;
      map.set(k, cur);

      const m = modelMap.get(s.model || s.provider) ?? { tokens: 0, cost: 0, runs: 0 };
      m.tokens += tok;
      m.cost += cost;
      m.runs += 1;
      modelMap.set(s.model || s.provider, m);

      tTokens += tok;
      tCost += cost;
    }

    const today = new Date();
    today.setHours(0, 0, 0, 0);
    const list: Array<{ date: string; runs: number; tokens: number; cost: number }> = [];
    let peak = 1;
    for (let back = 363; back >= 0; back -= 1) {
      const d = new Date(today.getTime() - back * 86_400_000);
      const k = dayKey(d.getTime());
      const entry = map.get(k) ?? { runs: 0, tokens: 0, cost: 0 };
      if (entry.tokens > peak) peak = entry.tokens;
      list.push({ date: k, ...entry });
    }

    return {
      cells: list,
      maxTokens: peak,
      totalTokens: tTokens,
      totalCost: tCost,
      totalRuns: filtered.length,
      byModel: [...modelMap.entries()]
        .map(([name, v]) => ({ name, ...v }))
        .sort((a, b) => b.tokens - a.tokens)
        .slice(0, 6),
    };
  }, [filtered]);

  const exportPng = () => {
    const scale = 2;
    const width = 760;
    const height = 280;
    const canvas = document.createElement("canvas");
    canvas.width = width * scale;
    canvas.height = height * scale;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.scale(scale, scale);

    // Background card
    ctx.fillStyle = "#111214";
    ctx.fillRect(0, 0, width, height);
    ctx.fillStyle = "#f4f4f5";
    ctx.font = "600 16px -apple-system, BlinkMacSystemFont, sans-serif";
    ctx.fillText("Misty Usage & Cost — 365-Day Heatmap", 24, 34);
    ctx.fillStyle = "#9ba1a6";
    ctx.font = "400 12px -apple-system, BlinkMacSystemFont, sans-serif";
    ctx.fillText(
      `${totalRuns.toLocaleString()} runs, ${totalTokens.toLocaleString()} tokens, $${totalCost.toFixed(2)}`,
      24,
      54,
    );

    const startX = 24;
    const startY = 74;
    const cell = 11;
    const gap = 2.5;
    cells.forEach((c, idx) => {
      const col = Math.floor(idx / 7);
      const row = idx % 7;
      const ratio = c.tokens > 0 ? Math.max(0.15, c.tokens / maxTokens) : 0;
      ctx.fillStyle =
        ratio === 0 ? "#1e2024" : ratio < 0.35 ? "#1e3a5f" : ratio < 0.7 ? "#2563eb" : "#60a5fa";
      ctx.fillRect(startX + col * (cell + gap), startY + row * (cell + gap), cell, cell);
    });

    ctx.fillStyle = "#9ba1a6";
    ctx.font = "500 11px -apple-system, BlinkMacSystemFont, sans-serif";
    let y = 195;
    ctx.fillText("Top models:", 24, y);
    y += 18;
    for (const m of byModel.slice(0, 4)) {
      ctx.fillStyle = "#e4e4e7";
      ctx.fillText(
        `${m.name} — ${m.runs} runs, ${m.tokens.toLocaleString()} tokens, $${m.cost.toFixed(2)}`,
        24,
        y,
      );
      y += 16;
    }

    const link = document.createElement("a");
    link.download = `misty-usage-heatmap-${dayKey(Date.now())}.png`;
    link.href = canvas.toDataURL("image/png");
    link.click();
    notify({ message: "Exported 365-day usage heatmap PNG." });
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <Text bare className="text-tone-blue">
              <CalendarDays aria-hidden="true" />
            </Text>
            <DialogTitle>Year Usage Heatmap &amp; Breakdown</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="flex items-center gap-2">
            <OptionSelect
              aria-label="Filter by computer"
              value={hostFilter}
              className="w-40"
              options={[
                { value: "all", label: "All computers" },
                { value: "local", label: "This computer" },
                ...computers.map((c) => ({ value: c.id, label: c.name || c.platform })),
              ]}
              onValueChange={setHostFilter}
            />
            <OptionSelect
              aria-label="Filter by harness"
              value={harnessFilter}
              className="w-36"
              options={[
                { value: "all", label: "All harnesses" },
                ...harnesses.map((h) => ({ value: h, label: h })),
              ]}
              onValueChange={setHarnessFilter}
            />
            <OptionSelect
              aria-label="Filter by model"
              value={modelFilter}
              className="w-48"
              options={[
                { value: "all", label: "All models" },
                ...models.map((m) => ({ value: m, label: m })),
              ]}
              onValueChange={setModelFilter}
            />
          </div>

          {loading || remoteLoading ? (
            <PaneLoading row label="Loading usage" />
          ) : remoteNotice ? (
            <Text size="caption" tone="muted">
              {remoteNotice}
            </Text>
          ) : null}

          <div className="grid grid-cols-3 gap-2.5">
            <Surface tone="faint" radius="md" className="p-3">
              <Text size="caption" tone="muted">
                Runs
              </Text>
              <Text size="title" className="tabular-nums">
                {totalRuns.toLocaleString()}
              </Text>
            </Surface>
            <Surface tone="faint" radius="md" className="p-3">
              <Text size="caption" tone="muted">
                Tokens
              </Text>
              <Text size="title" className="tabular-nums">
                {totalTokens.toLocaleString()}
              </Text>
            </Surface>
            <Surface tone="faint" radius="md" className="p-3">
              <Text size="caption" tone="muted">
                Estimated cost
              </Text>
              <Text size="title" className="tabular-nums">
                ${totalCost.toFixed(2)}
              </Text>
            </Surface>
          </div>

          <div className="overflow-x-auto rounded-[var(--radius-md)] border border-[var(--workbench-divider)] p-3">
            <div className="grid grid-flow-col grid-rows-7 gap-1">
              {cells.map((c) => {
                const ratio = c.tokens > 0 ? Math.max(0.15, c.tokens / maxTokens) : 0;
                const bg =
                  ratio === 0
                    ? "bg-row-hover"
                    : ratio < 0.35
                      ? "bg-tone-blue/30"
                      : ratio < 0.7
                        ? "bg-tone-blue/65"
                        : "bg-tone-blue";
                return (
                  <Tooltip
                    key={c.date}
                    content={`${c.date}: ${c.runs} runs, ${c.tokens.toLocaleString()} tokens, $${c.cost.toFixed(2)}`}
                  >
                    <div className={`size-2.5 rounded-[2px] ${bg}`} />
                  </Tooltip>
                );
              })}
            </div>
          </div>

          {byModel.length > 0 ? (
            <div className="flex flex-col gap-1.5">
              <Text size="caption" weight="medium">
                Top models
              </Text>
              <div className="flex flex-wrap gap-1.5">
                {byModel.map((m) => (
                  <Badge key={m.name}>
                    {m.name}: {m.runs} runs, ${m.cost.toFixed(2)}
                  </Badge>
                ))}
              </div>
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter
          start={
            <Button variant="secondary" icon={Download} onClick={exportPng}>
              Export PNG
            </Button>
          }
        >
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
