import { useCallback, useEffect, useState } from "react";
import { askApp } from "@misty/work/host/app_requests";
import { parseHostId } from "@misty/work/project/remote_folder";
import { usageLimits, windowLength, type LimitWindow } from "@/features/engine-config/usage";
import { mergeLimitWindows, useLatestTurnLimits } from "./chat_session";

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
  const read = useCallback(
    async (refresh: boolean, current: () => boolean) => {
      if (!supported || !reports(engine)) return;
      setBusy(true);
      const [windows] = await Promise.all([
        readLimits(engine, hostId, refresh).catch((): LimitWindow[] => []),
        refresh ? new Promise((done) => setTimeout(done, MIN_SPIN_MS)) : null,
      ]);
      if (!current()) return;
      setPolled(windows);
      setBusy(false);
    },
    [engine, hostId, supported],
  );
  useEffect(() => {
    let current = true;
    setPolled([]);
    setBusy(false);
    void read(false, () => current);
    return () => {
      current = false;
    };
  }, [read]);
  const plans = mergeLimitWindows(polled, live).sort(
    (a, b) => Number(b.kind === "session") - Number(a.kind === "session"),
  );
  return { plans, busy, supported, refresh: () => void read(true, () => true) };
}

export function limitName(window: LimitWindow): string {
  if (window.label) return window.label;
  if (window.kind === "weekly") return "Weekly";
  if (window.windowSeconds) return windowLength(window.windowSeconds);
  return "Plan";
}
