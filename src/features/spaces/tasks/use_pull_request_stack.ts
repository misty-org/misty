// Scoped adaptation of T3 Code's usePullRequestStack and PullRequestDetailPanel.
// MIT, Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  allowsSinglePullRequestMerge,
  notify,
  pullRequestStackMergeScope,
  stackRebaseScope,
  type PullRequestStack,
  type PullRequestStackPanelProps,
} from "@misty/ui";
import { repositoryForgeAPI, type ForgePullRequest } from "@/features/agents/project_repository";
import { pullRequestScope } from "./pull_request_scope";
import type { LocalTrackerTarget } from "./tracker_pages";
import type { PrStateFilter } from "./PullRequestList";

type Scope = NonNullable<ReturnType<typeof pullRequestScope>>;
type Read = { scope: Scope; stack?: PullRequestStack | null; error?: string };
const failed = "Couldn’t verify GitHub stack membership. Refresh before merging.";

// Show reviewed host messages only. Never render raw CLI or provider output.
function stackFailure(cause: unknown, rebase: boolean) {
  if (cause === "This pull request or stack changed. Refresh the review.") return cause;
  if (rebase) {
    if (
      cause === "Check write access, active auto-merges and the repository for every open layer." ||
      cause === "Couldn’t prepare the rebase. Check the branch heads and GitHub access." ||
      (typeof cause === "string" &&
        /^Couldn’t rebase #[1-9][0-9]{0,15}\. No remote branches changed\.$/.test(cause))
    )
      return cause;
    return "Couldn’t confirm the stack rebase. Check GitHub and refresh before trying again.";
  }
  return cause === "GitHub refused this stack merge. Check branch rules and required reviews."
    ? cause
    : "Couldn’t confirm the stack merge. Check GitHub and refresh before trying again.";
}

function verified(stack: PullRequestStack, pr: ForgePullRequest) {
  const numbers = new Set<number>();
  if (
    !Number.isSafeInteger(stack.number) ||
    stack.number < 1 ||
    !stack.base.trim() ||
    !stack.viewer.trim() ||
    !Array.isArray(stack.layers)
  )
    return false;
  for (const layer of stack.layers) {
    if (
      !Number.isSafeInteger(layer.number) ||
      layer.number < 1 ||
      numbers.has(layer.number) ||
      !layer.headBranch.trim() ||
      typeof layer.title !== "string" ||
      typeof layer.isDraft !== "boolean" ||
      !["open", "closed", "merged"].includes(layer.state) ||
      typeof layer.headSha !== "string" ||
      (layer.headSha && !/^[0-9a-f]{40}$/i.test(layer.headSha))
    )
      return false;
    numbers.add(layer.number);
  }
  const selected = stack.layers.find((layer) => layer.number === pr.number);
  return (
    !!selected &&
    selected.state === pr.state.toLowerCase() &&
    selected.isDraft === !!pr.isDraft &&
    selected.headSha.toLowerCase() === pr.headSha?.toLowerCase()
  );
}

export function usePullRequestStack({
  pr,
  listRevision,
  checkout,
  webUrl,
  spaceId,
  projectId,
  filter,
  loading,
  failedList,
  busy,
  setBusy,
  readOptions,
  pickItem,
  reload,
  onMerged,
}: {
  pr: ForgePullRequest | null;
  listRevision: number;
  checkout: string;
  webUrl: string | null;
  spaceId?: string;
  projectId?: string;
  filter: PrStateFilter;
  loading: boolean;
  failedList: boolean;
  busy: boolean;
  setBusy(value: boolean): void;
  readOptions: PullRequestStackPanelProps["readOptions"];
  pickItem(item: LocalTrackerTarget): void;
  reload(): void;
  onMerged(number: number): Promise<void>;
}) {
  // Account and Space changes invalidate this exact snapshot, even if the
  // user returns to an identically numbered PR before a read finishes.
  const scope = useMemo(() => {
    if (!pr) return;
    const source = pullRequestScope(pr, checkout, webUrl, spaceId, false);
    return source && !source.gitlab ? { ...source, listRevision } : undefined;
  }, [pr, checkout, webUrl, spaceId, listRevision]);
  const [result, setResult] = useState<Read>();
  const [reviewing, setReviewing] = useState<PullRequestStackPanelProps["reviewing"]>(null);
  const current = useRef<Scope | null>(null);
  const writing = useRef(false);
  const live = useCallback(() => !!scope && current.current === scope && scope.current(), [scope]);
  useLayoutEffect(() => {
    setReviewing(null);
    setResult(undefined);
    if (!scope || !pr || loading || failedList) return;
    let active = true;
    current.current = scope;
    const invalidate = () => {
      active = false;
      current.current = null;
      setReviewing(null);
      setResult({ scope, error: "Reopen the review in the original account and Space." });
    };
    const detach = scope.onInvalidate(invalidate);
    void (async () => {
      try {
        scope.verify();
        const data = await repositoryForgeAPI.readPullRequestStack(scope.target);
        if (!active) return;
        if (!live()) return invalidate();
        if (data !== null && !verified(data, pr)) throw Error(failed);
        setResult({ scope, stack: data });
      } catch {
        if (active) setResult({ scope, error: failed });
      }
    })();
    return () => {
      active = false;
      current.current = null;
      detach();
    };
  }, [pr, scope, loading, failedList, live]);

  const read = !loading && !failedList && result?.scope === scope ? result : undefined;
  const stack = read?.stack;
  const single = allowsSinglePullRequestMerge({
    supportsStackActions: !!scope,
    hasStack: !!stack,
    stackPending: stack === undefined,
    stackError: read?.error ?? null,
  });
  const checkedOptions = useCallback(async () => {
    if (!live()) throw Error(failed);
    const options = await readOptions();
    if (!live()) throw Error(failed);
    return options;
  }, [readOptions, live]);

  function singleTarget() {
    if (!single || (scope && !live())) throw Error(failed);
    return scope?.target;
  }

  let panel: PullRequestStackPanelProps | undefined;
  if (scope && stack !== null) {
    const { target } = scope;
    panel = {
      stack,
      error: failedList ? "Refresh the pull request before merging." : read?.error,
      number: target.number,
      remote: target.remote,
      busy: busy || !scope.current(),
      reviewing,
      autoMerge: pr?.autoMerge,
      onReview: setReviewing,
      readOptions: checkedOptions,
      onRetry: () => {
        if (scope.current() && !busy) reload();
      },
      onSelect(layer) {
        if (!live() || busy || !stack?.layers.includes(layer)) return;
        pickItem({
          number: layer.number,
          projectId: projectId ?? "",
          url: target.remote + "/pull/" + layer.number,
          tracker: { account: target.account, remote: target.remote },
          filter: filter === "all" || filter === layer.state ? filter : "all",
        });
      },
      async onConfirm(method) {
        if (
          busy ||
          !reviewing ||
          writing.current ||
          !stack ||
          !live() ||
          pr?.state.toLowerCase() !== "open"
        )
          return;
        const rebase = reviewing === "rebase";
        const cancel = reviewing === "disable";
        const enable = reviewing === "enable";
        if (rebase) {
          const update = stackRebaseScope(stack, target.number, pr.autoMerge);
          if (!update || update.blocker || method !== null) return;
        } else if (cancel) {
          if (pr.autoMerge !== true || method !== null) return;
        } else if (
          pr.autoMerge ||
          (enable && pr.autoMerge !== false) ||
          !method ||
          pullRequestStackMergeScope(stack, target.number).blocker
        )
          return;
        writing.current = true;
        setBusy(true);
        try {
          if (rebase) {
            const result = await repositoryForgeAPI.rebasePullRequestStack(target, stack);
            if (!live()) return;
            if (result !== "rebased" && result !== "unchanged") throw Error();
            setReviewing(null);
            notify({
              message:
                result === "rebased"
                  ? `Rebased stack #${stack.number} onto ${stack.base}.`
                  : `Stack #${stack.number} was already up to date.`,
            });
            reload();
            return;
          }
          const outcome =
            reviewing === "merge" && method
              ? await repositoryForgeAPI.mergePullRequestStack(target, stack, method)
              : await repositoryForgeAPI.autoMergePullRequestStack(target, stack, method, enable);
          if (!live()) return;
          setReviewing(null);
          if (outcome === "merged") {
            notify({ message: `Merged stack #${stack.number} through #${target.number}.` });
            await onMerged(target.number);
          } else if ((enable && outcome === "enabled") || (cancel && outcome === "disabled")) {
            notify({ message: `Stack auto-merge ${outcome} through #${target.number}.` });
            reload();
          } else {
            setResult({
              scope,
              error: "GitHub hasn’t confirmed the merge. Check GitHub before refreshing.",
            });
          }
        } catch (cause) {
          if (!live()) return;
          setReviewing(null);
          setResult({ scope, error: stackFailure(cause, rebase) });
        } finally {
          writing.current = false;
          setBusy(false);
        }
      },
    };
  }
  return { single, singleTarget, panel, reviewing };
}
