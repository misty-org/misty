import { useCallback, useEffect, useRef, useState } from "react";
import {
  AgentLogo,
  MenuCheckItem,
  glyphSize,
  StatusBarUsageArea,
  type UsageDisplay,
  type UsageProvider,
} from "@misty/ui";
import {
  canCheck,
  checkExplanation,
  limitProviderIds as providerIds,
  limitProviderNames as providerNames,
  providerUsage,
} from "@misty/work/usage/provider_usage";
import {
  cachedUsageLimits,
  checkCliUsage,
  usageLimits,
  type CheckableProvider,
  type LimitProviderId,
  type ProviderLimits,
} from "@/features/engine-config/usage";
import { useShortcutHandler } from "@/features/shortcuts";
import { openSettings } from "@/features/settings";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { openHubSection } from "@/shared/lib/hub_route";
import { lazyPart } from "@/shared/lib/LazyPart";
import { useNavigationOwner } from "./shell_modes";

const RunUsageDashboard = lazyPart(() =>
  import("./RunUsageDashboard").then((m) => m.RunUsageDashboard),
);

const LIVE_REFRESH_MS = 5 * 60_000;
const liveProviders = ["claude", "codex"] as const;
type LiveProvider = (typeof liveProviders)[number];

type Preferences = { display: UsageDisplay; hidden: string[]; showMeters?: boolean };
const defaults: Preferences = { display: "used", hidden: [] };
const preferences = createDeviceSettingMap<Preferences>({
  scope: "shell.status-usage.v1",
  normalize(raw) {
    if (!raw || typeof raw !== "object") return undefined;
    const value = raw as Partial<Preferences>;
    return {
      showMeters: value.showMeters === true,
      display: value.display === "remaining" ? "remaining" : "used",
      hidden: Array.isArray(value.hidden)
        ? value.hidden.filter((id) => Object.hasOwn(providerNames, id))
        : [],
    };
  },
});

function providerRow(
  id: LimitProviderId,
  snapshot: ProviderLimits | undefined,
  onCheck: (provider: CheckableProvider) => void,
): UsageProvider {
  return {
    ...providerUsage(id, snapshot),
    icon: <AgentLogo agent={id} size={glyphSize.compact} />,
    check:
      snapshot && canCheck(id)
        ? { explanation: checkExplanation(id), onConfirm: () => onCheck(id) }
        : undefined,
  };
}

function LocalUsage({ owner }: { owner: string }) {
  const [dashboard, setDashboard] = useState(false);
  useShortcutHandler("usage.open", () => setDashboard(true), !dashboard);
  const choice = preferences.useEntry(owner) ?? defaults;
  const [snapshots, setSnapshots] = useState<ProviderLimits[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const reading = useRef(false);
  const running = useRef(false);
  const sequence = useRef(0);
  // A failed live read must not be replaced with a stale "ok" snapshot on focus.
  const lastLive = useRef<Partial<Record<LiveProvider, { at: number; row: ProviderLimits }>>>({});
  const check = async (id: CheckableProvider) => {
    if (running.current) return;
    running.current = true;
    ++sequence.current;
    setBusy(true);
    setError(undefined);
    try {
      const row = await checkCliUsage(id, true);
      if (row.id !== id) throw new Error("Usage report mismatch.");
      setSnapshots((current) => current.map((previous) => (previous.id === id ? row : previous)));
    } catch (reason) {
      const detail =
        typeof reason === "string" ? reason : reason instanceof Error ? reason.message : "";
      setError(detail || `Unable to check ${providerNames[id]} usage.`);
    } finally {
      running.current = false;
      setBusy(false);
    }
  };
  const load = useCallback(
    async (manual = false) => {
      if (reading.current || running.current) return;
      const request = ++sequence.current;
      reading.current = true;
      if (manual) setBusy(true);
      try {
        const result = await cachedUsageLimits();
        if (request !== sequence.current) return;
        const hidden = preferences.get(owner)?.hidden ?? [];
        const now = Date.now();
        const resolved = new Map<LiveProvider, ProviderLimits>();
        const toFetch: LiveProvider[] = [];
        const fallbacks = new Map<LiveProvider, ProviderLimits>();
        for (const id of liveProviders) {
          const cached = result.providers.find((row) => row.id === id);
          if (!cached) continue;
          const previous = lastLive.current[id];
          const fallback =
            previous && previous.at >= (cached.fetchedAt ?? 0) ? previous.row : cached;
          fallbacks.set(id, fallback);
          if (!hidden.includes(id)) {
            const since = Math.max(cached.fetchedAt ?? 0, previous?.at ?? 0);
            if (manual || now < since || now - since >= LIVE_REFRESH_MS) {
              toFetch.push(id);
            } else {
              resolved.set(id, fallback);
            }
          } else {
            resolved.set(id, cached);
          }
        }
        if (toFetch.length > 0) {
          // Keep the other providers usable while live usage reads are in flight.
          setSnapshots((current) =>
            result.providers.map((row) => {
              if (toFetch.includes(row.id as LiveProvider)) {
                return current.find((item) => item.id === row.id) ?? row;
              }
              return row;
            }),
          );
          setBusy(true);
          try {
            const live = await usageLimits({ providers: toFetch, refresh: manual });
            if (request !== sequence.current) return;
            for (const id of toFetch) {
              const fallback = fallbacks.get(id)!;
              const found = live.providers.find((row) => row.id === id);
              const next: ProviderLimits = found ?? { ...fallback, status: "error", error: null };
              resolved.set(id, next);
              lastLive.current[id] = { at: now, row: next };
            }
          } catch {
            if (request !== sequence.current) return;
            for (const id of toFetch) {
              const fallback = fallbacks.get(id)!;
              const next: ProviderLimits = { ...fallback, status: "error", error: null };
              resolved.set(id, next);
              lastLive.current[id] = { at: now, row: next };
            }
          }
        }
        setSnapshots(
          result.providers.map((row) =>
            row.id === "claude" || row.id === "codex" ? (resolved.get(row.id) ?? row) : row,
          ),
        );
        setError(undefined);
      } catch {
        if (request !== sequence.current) return;
        setError("Could not read local usage. Refresh to try again.");
      } finally {
        reading.current = false;
        if (request === sequence.current) setBusy(false);
      }
    },
    [owner],
  );
  useEffect(() => {
    const read = () => {
      if (!document.hidden) void load();
    };
    read();
    const timer = window.setInterval(read, 30_000);
    document.addEventListener("visibilitychange", read);
    window.addEventListener("focus", read);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", read);
      window.removeEventListener("focus", read);
    };
  }, [load]);

  const providers = providerIds.map((id) =>
    providerRow(
      id,
      snapshots.find((row) => row.id === id),
      check,
    ),
  );
  const hasProxyError = snapshots.some(
    (row) =>
      (row.status === "offline" || row.status === "error") && /\bproxy\b/i.test(row.error ?? ""),
  );
  return (
    <>
      <StatusBarUsageArea
        providers={providers}
        onDashboard={() => setDashboard(true)}
        onNetworkSettings={hasProxyError ? () => openSettings("network") : undefined}
        display={choice.display}
        showMeters={choice.showMeters}
        hidden={choice.hidden}
        onDisplayChange={(display) =>
          preferences.set(owner, (current) => ({ ...(current ?? defaults), display }))
        }
        onHiddenChange={(hidden) =>
          preferences.set(owner, (current) => ({ ...(current ?? defaults), hidden }))
        }
        busy={busy}
        error={error}
        onRefresh={() => void load(true)}
        onManage={() => openHubSection("engines-clis")}
      />
      {dashboard && (
        <RunUsageDashboard
          providers={providers}
          display={choice.display}
          onClose={() => setDashboard(false)}
          refreshLimits={() => void load(true)}
          error={error}
          busy={busy}
        />
      )}
    </>
  );
}

export function StatusUsage() {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  return <LocalUsage key={owner} owner={owner} />;
}

// Read the same profile preferences as the roster. A right-click should work
// even when the current width leaves room for only the usage button.
export function UsageVisibilityOptions() {
  const { account, profile } = useNavigationOwner();
  const owner = JSON.stringify([account, profile]);
  const { hidden, showMeters } = preferences.useEntry(owner) ?? defaults;
  return (
    <>
      <MenuCheckItem
        label="Show usage meters"
        checked={!!showMeters}
        onCheckedChange={(on) =>
          preferences.set(owner, (previous) => ({ ...(previous ?? defaults), showMeters: on }))
        }
      />
      {providerIds.map((id) => (
        <MenuCheckItem
          key={id}
          icon={<AgentLogo agent={id} size={glyphSize.compact} />}
          label={providerNames[id] + " usage"}
          checked={!hidden.includes(id)}
          onCheckedChange={(on) =>
            preferences.set(owner, (previous) => {
              const current = previous ?? defaults;
              return {
                ...current,
                hidden: on
                  ? current.hidden.filter((key) => key !== id)
                  : [...new Set([...current.hidden, id])],
              };
            })
          }
        />
      ))}
    </>
  );
}
