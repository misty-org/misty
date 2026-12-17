import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";

const pageSize = 100;

// T3 and Workbench share one history protocol. Later pages always use
// the first page's tip so a new commit cannot displace old rows.
export function useCheckoutHistory<T extends { sha: string }>(
  checkout: string,
  fetchCommits: (folder: string, limit: number, anchor?: string, offset?: number) => Promise<T[]>,
) {
  const [commits, setCommits] = useState<T[]>([]);
  const [loading, setLoading] = useState(false);
  const [appending, setAppending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const request = useRef<symbol | undefined>(undefined);
  const read = useCallback(
    async (previous?: T[]) => {
      if (!checkout) return;
      const token = Symbol();
      request.current = token;
      setLoading(!previous);
      setAppending(!!previous);
      setError(null);
      try {
        const page = previous
          ? await fetchCommits(checkout, pageSize, previous[0]?.sha, previous.length)
          : await fetchCommits(checkout, pageSize);
        if (request.current !== token) return;
        const known = new Set(previous?.map((item) => item.sha));
        const added = page.filter((item) => !known.has(item.sha));
        setMore(page.length === pageSize && added.length === page.length);
        setCommits(previous ? [...previous, ...added] : added);
      } catch (cause) {
        if (request.current !== token) return;
        if (!previous) setCommits([]);
        setError(
          cause instanceof Error
            ? cause.message
            : typeof cause === "string"
              ? cause
              : "Could not load commits.",
        );
      } finally {
        if (request.current === token) {
          setLoading(false);
          setAppending(false);
        }
      }
    },
    [checkout, fetchCommits],
  );
  const reload = useCallback(() => {
    void read();
  }, [read]);
  useCheckoutUpdates(checkout, reload);
  useLayoutEffect(() => {
    setCommits([]);
    setError(null);
    setMore(false);
    setLoading(false);
    setAppending(false);
    reload();
    return () => {
      request.current = undefined;
    };
  }, [reload]);
  return {
    commits,
    loading,
    appending,
    more,
    error,
    reload,
    loadMore: () => {
      if (more && !loading && !appending) void read(commits);
    },
  };
}
