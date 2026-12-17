// Adapted from Orca's hosted-review/review-refresh-policy.ts (MIT © 2026
// Lovecast Inc., see NOTICE). This view only polls the visible, idle review.
import { useEffect, useRef } from "react";
import type { PullRequestMergeOptions } from "@misty/ui";
import type { ForgePullRequest } from "@/features/agents/project_repository";
import type { SourceControl } from "@/features/settings/source_control";

export function withMergePreference(
  options: PullRequestMergeOptions,
  method: SourceControl["merge"],
) {
  const allowed =
    method === "merge"
      ? options.mergeCommitAllowed
      : method === "rebase"
        ? options.rebaseMergeAllowed
        : method === "squash"
          ? options.squashMergeAllowed
          : false;
  return allowed === true
    ? { ...options, viewerDefaultMergeMethod: method.toUpperCase() }
    : options;
}

const factors = { default: 1, reduced: 5, minimal: 10 };

export function reviewInterval(
  cadence: SourceControl["refresh"],
  review?: Pick<ForgePullRequest, "state" | "checks"> | null,
) {
  if (cadence === "off") return null;
  const state = review?.state.toLowerCase();
  if (
    state === "merged" &&
    review?.checks &&
    review.checks.every((check) =>
      /^(success|completed|failure|failed|skipped|cancelled|neutral|timed_out|error)$/i.test(
        check.status,
      ),
    )
  )
    return null;
  return (state === "closed" ? 15 : 1) * 60_000 * factors[cadence];
}

export function useReviewRefresh(interval: number | null, reload: () => Promise<void>) {
  const panel = useRef<HTMLElement>(null);
  useEffect(() => {
    const node = panel.current;
    if (!node || !interval || !window.IntersectionObserver) return;
    let timer: number | undefined;
    let visible = false;
    let disposed = false;
    let fetching = false;
    const schedule = () => {
      window.clearTimeout(timer);
      if (disposed || fetching || !visible || document.visibilityState !== "visible") return;
      timer = window.setTimeout(() => {
        if (disposed || !visible || !node.isConnected || document.visibilityState !== "visible")
          return;
        if (node.querySelector("input:focus,textarea:focus,[contenteditable=true]:focus")) {
          schedule();
          return;
        }
        fetching = true;
        void reload().then(
          () => {
            fetching = false;
            schedule();
          },
          () => {
            fetching = false;
          },
        );
      }, interval);
    };
    const observer = new IntersectionObserver((entries) => {
      visible = !!entries.at(-1)?.isIntersecting;
      schedule();
    });
    observer.observe(node);
    document.addEventListener("visibilitychange", schedule);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      observer.disconnect();
      document.removeEventListener("visibilitychange", schedule);
    };
  }, [interval, reload]);
  return panel;
}
