// Based on Orca's pr-files-combined-diff-signature and combined-diff-view-tab-scope.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useMemo, useState } from "react";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { useUserStore } from "@/features/account/core";
import {
  useProfileWindowStore,
  useSpaceWindowStore,
  useWorkspaceViewId,
} from "@/features/app-windows";
import type { ForgePullRequest, GitPatchDiff } from "@/features/agents/project_repository";

interface ReviewSource {
  spaceId?: string;
  checkout: string;
  sha?: string;
  compareKey?: string;
  parentNumber?: number;
  pr?: ForgePullRequest;
}

// The base can advance without changing a PR's head SHA. Include all patch
// bytes in a small invalidation hint without retaining any bodies. Never
// authorize a read, post or provider operation based on presentation state.
function patchHint(patch: string) {
  let hash = 2166136261;
  for (let index = 0; index < patch.length; index++)
    hash = Math.imul(hash ^ patch.charCodeAt(index), 16777619);
  return hash >>> 0;
}

export function useReviewViewKey(source: ReviewSource, diff: GitPatchDiff | null) {
  const account = useUserStore((state) => state.me?.id || state.accountId);
  const profile = useProfileWindowStore((state) => state.profile.id);
  const windowId = useProfileWindowStore((state) => state.windowId);
  const activeSpace = useSpaceWindowStore((state) => state.identity.spaceId);
  const tab = useWorkspaceViewId();
  const { spaceId, checkout, sha, parentNumber, compareKey, pr } = source;
  const identity = JSON.stringify([
    account,
    readAPISessionGeneration(),
    profile,
    windowId,
    activeSpace,
    spaceId,
    tab,
    checkout,
    pr
      ? ["request", pr.url, pr.number, pr.headSha ?? pr.ciHeadSha, pr.baseRef]
      : ["commit", sha, parentNumber, compareKey],
  ]);
  // A kept background surface must not transfer an earlier diff to a new owner.
  const [mounted] = useState(identity);
  const shape = useMemo(() => {
    if (!diff?.files.length || diff.files.length > 4000) return;
    const paths = new Set<string>();
    for (const file of diff.files) {
      if (paths.has(file.path)) return;
      paths.add(file.path);
    }
    return diff.files.map((file) => [
      file.path,
      file.previousPath,
      file.added,
      file.removed,
      patchHint(file.patch),
    ]);
  }, [diff]);
  if (
    !tab ||
    !account ||
    !shape ||
    mounted !== identity ||
    isAPISessionTransitioning() ||
    !(pr ? pr.headSha : sha)
  )
    return;
  return JSON.stringify([identity, shape]);
}
