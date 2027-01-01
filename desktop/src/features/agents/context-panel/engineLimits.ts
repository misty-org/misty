import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { parseHostId } from "@misty/core/project/remoteFolder";
import { usageLimits, windowLength, type LimitWindow } from "@features/agents/engine-config/usage";
import { mergeLimitWindows, useLatestTurnLimits } from "./chatSession";

const MIN_SPIN_MS = 600;
type Reporting = "claude" | "codex";
const reports = (engine: string): engine is Reporting => engine === "claude" || engine === "codex";

/** The limits belong to the sign-in on the computer that runs the agent, so that computer is asked. */
async function readLimits(engine: Reporting, hostId: string, refresh: boolean) {
  const host = parseHostId(hostId);
  const { providers } = host
    ? await askApp(host.name, "usage.limits", { refresh })
    : await usageLimits({ providers: [engine], refresh });
  const provider = providers.find((item) => item.id === engine);
  return provider?.status === "ok" ? provider.windows : [];
}

/** What is left of the plan the chat's agent runs on. `hostId` names another computer it runs on. */
export function useEngineLimits(engine: string, hostId = "") {
  const live = useLatestTurnLimits();
  // An SSH server has no Misty app to ask, and this computer's own limits may be another account's.
  const supported = reports(engine) && parseHostId(hostId)?.kind !== "ssh";
  const [polled, setPolled] = useState<LimitWindow[]>([]);
  const [busy, setBusy] = useState(false);
  // What the last turn said when the person refreshed. Until a newer turn says more, it is the older of the two.
  const [outdated, setOutdated] = useState<typeof live>();
  const latestLive = useRef(live);
  useLayoutEffect(() => {
    latestLive.current = live;
  });
  const read = useCallback(
    async (refresh: boolean, current: () => boolean) => {
      if (!supported || !reports(engine)) return;
      setBusy(true);
      const [windows] = await Promise.all([
        readLimits(engine, hostId, refresh).catch((): LimitWindow[] => []),
        refresh ? new Promise((done) => setTimeout(done, MIN_SPIN_MS)) : null,
      ]);
      if (!current()) return;
      setBusy(false);
      // A refresh that got no answer leaves what is known.
      if (refresh && !windows.length) return;
      setPolled(windows);
      if (refresh) setOutdated(latestLive.current);
    },
    [engine, hostId, supported],
  );
  useEffect(() => {
    let current = true;
    setPolled([]);
    setOutdated(undefined);
    setBusy(false);
    void read(false, () => current);
    return () => {
      current = false;
    };
  }, [read]);
  const newer =
    live === outdated ? live.filter(({ id }) => !polled.some((window) => window.id === id)) : live;
  const plans = mergeLimitWindows(polled, newer).sort(
    (a, b) => Number(b.kind === "session") - Number(a.kind === "session"),
  );
  return { plans, busy, supported, refresh: () => read(true, () => true) };
}

export function limitName(window: LimitWindow): string {
  if (window.label) return window.label;
  if (window.kind === "weekly") return "Weekly";
  if (window.windowSeconds) return windowLength(window.windowSeconds);
  return "Plan";
}
