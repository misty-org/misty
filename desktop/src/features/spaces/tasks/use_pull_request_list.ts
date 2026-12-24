import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { formatForgeError } from "@misty/work/git/forge_words";
import { repositoryForgeAPI, type ForgePullRequest } from "@/features/agents/project_repository";
import { reviewThreadOwner } from "./inline_review_threads";
import type { PrStateFilter } from "./PullRequestList";
import {
  includeTrackerSelection,
  type LocalTrackerTarget as TrackerTarget,
} from "@misty/work/git/tracker_pages";

export function usePullRequestList(
  checkout: string,
  initialItem: TrackerTarget | undefined,
  defaultFilter: PrStateFilter,
) {
  const [stateFilter, setStateFilter] = useState<PrStateFilter>(
    initialItem?.filter ?? defaultFilter,
  );
  // A successful reload invalidates a stack confirmation even when React
  // batches the progress indicators and cached PR objects are unchanged.
  const [listRevision, setListRevision] = useState(0);
  const [prs, setPrs] = useState<ForgePullRequest[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [openTabs, setOpenTabs] = useState<number[]>(initialItem ? [initialItem.number] : []);
  const pendingItem = useRef(initialItem);
  const revealSelection = useRef(false);
  const [activeNumber, setActiveNumber] = useState<number | null>(initialItem?.number ?? null);
  const owner = useRef(reviewThreadOwner()).current;
  const request = useRef<symbol | null>(null);
  const load = useCallback(async () => {
    const current = Symbol();
    request.current = current;
    setLoading(true);
    setError(null);
    try {
      const verify = () => {
        if (owner !== reviewThreadOwner())
          throw Error("Reopen this review in its original account and Space.");
      };
      verify();
      let list = await repositoryForgeAPI.pullRequests(checkout, stateFilter);
      verify();
      if (current !== request.current) return;
      // Equal numbers across repositories must never open a different review.
      const target = pendingItem.current;
      if (target && target.filter === stateFilter) {
        const selected = await includeTrackerSelection(
          list,
          target,
          checkout,
          repositoryForgeAPI.trackerPullRequest,
        );
        if (request.current !== current) return;
        verify();
        if (!selected) {
          setError("This item is no longer in the project list. Go back and refresh all projects.");
          return;
        }
        list = selected;
        if (revealSelection.current) {
          revealSelection.current = false;
          setActiveNumber(target.number);
          setOpenTabs((tabs) => (tabs.includes(target.number) ? tabs : [...tabs, target.number]));
        }
      }
      // Older selections need the same verified read on refresh. A filter
      // change abandons the selection instead of pinning it across states.
      if (!target?.tracker || target.filter !== stateFilter) {
        pendingItem.current = undefined;
        revealSelection.current = false;
      }
      setListRevision((value) => value + 1);
      setPrs(list);
      setActiveNumber((prev) => {
        if (prev && list.some((item) => item.number === prev)) return prev;
        const first = list[0]?.number ?? null;
        if (first !== null) {
          setOpenTabs((tabs) => (tabs.includes(first) ? tabs : [...tabs, first]));
        }
        return first;
      });
    } catch (cause) {
      if (current === request.current)
        setError(formatForgeError(cause, "Couldn't load pull requests."));
    } finally {
      if (current === request.current) setLoading(false);
    }
  }, [checkout, stateFilter, owner]);

  // A late mutation must refresh the current filter, never the one from the
  // render where it started. A checkout switch unmounts this entire view.
  const refresh = useRef<typeof load | null>(null);
  useLayoutEffect(() => {
    refresh.current = load;
    return () => {
      refresh.current = null;
      request.current = null;
    };
  }, [load]);

  useEffect(() => {
    void load();
    return () => {
      request.current = null;
    };
  }, [load]);

  const activePr = prs.find((item) => item.number === activeNumber) ?? prs[0] ?? null;
  const selectPr = (number: number) => {
    revealSelection.current = false;
    setActiveNumber(number);
    setOpenTabs((tabs) => (tabs.includes(number) ? tabs : [...tabs, number]));
  };

  const visibleTabs = openTabs.flatMap(
    (number) => prs.find((item) => item.number === number) ?? [],
  );
  const closeTab = (number: number) => {
    setOpenTabs((tabs) => tabs.filter((n) => n !== number));
    if (activeNumber === number) {
      setActiveNumber(visibleTabs.filter((tab) => tab.number !== number).at(-1)?.number ?? null);
    }
  };

  const pickItem = (item: TrackerTarget) => {
    pendingItem.current = item;
    revealSelection.current = true;
    if (item.filter !== stateFilter) setStateFilter(item.filter);
    else void load();
  };
  return {
    stateFilter,
    setStateFilter,
    prs,
    listRevision,
    loading,
    error,
    pendingItem,
    activePr,
    refresh,
    load,
    selectPr,
    visibleTabs,
    closeTab,
    pickItem,
  };
}
