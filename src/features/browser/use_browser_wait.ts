// Adapted from Orca 298e0587 browser-navigation-stall-watchdog and
// use-browser-load-stall-status. MIT, Copyright (c) 2026 Lovecast Inc.
import { useEffect, useMemo, useState } from "react";

const waitMs = 5_000;

function hostName(url: string) {
  try {
    const { protocol, username, password, host } = new URL(url);
    if ((protocol === "https:" || protocol === "http:") && !username && !password) return host;
  } catch {
    // No hint for a placeholder or non-web page.
  }
}

// Only the current owner can see or act on a slow load. Store no page paths,
// keep no guest cache and never start a network request from the timer.
export function useBrowserWait(
  owner: string,
  page: string,
  url: string,
  loading: boolean | symbol | undefined,
) {
  const host = loading ? hostName(url) : undefined;
  const pending = useMemo(
    () => (owner && page && host && loading ? Symbol() : undefined),
    [owner, page, host, loading],
  );
  const [waiting, setWaiting] = useState<typeof pending>();
  useEffect(() => {
    if (!pending) return;
    const timer = window.setTimeout(() => setWaiting(pending), waitMs);
    return () => window.clearTimeout(timer);
  }, [pending]);
  return pending && waiting === pending ? host : undefined;
}
