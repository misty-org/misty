// Orca checks-tab-request-details and check-job-log execution ownership.
// MIT, Copyright (c) 2026 Lovecast Inc., see NOTICE.
import {
  apiSessionInvalidEvent,
  isAPISessionTransitioning,
  readAPIAccountId,
} from "@/api/client/session";
import type { ForgePullRequest } from "@/features/agents/project_repository";
import { currentProfile, onSpaceWindowSwitch, spaceWindow } from "@/features/app-windows";
import { reviewThreadOwner } from "./inline_review_threads";

// CI and reviewer controls share the same target. Offer native access only
// for an unambiguous provider check in this exact PR and approved repository.
export function pullRequestScope(
  pr: ForgePullRequest,
  folder: string,
  address: string | null,
  spaceId: string | undefined,
  disabled: boolean,
) {
  if (disabled || !folder || !address || !Number.isSafeInteger(pr.number) || pr.number < 1) return;
  const remote = address.replace(/\/$/, "").replace(/\.git$/i, "");
  const parts = /^https:\/\/(github|gitlab)\.com\/(.+)$/i.exec(remote);
  if (!parts) return;
  const path = parts[2]!.split("/");
  const gitlab = parts[1]!.toLowerCase() === "gitlab";
  const headSha = gitlab ? pr.ciHeadSha : pr.headSha;
  const account = readAPIAccountId();
  const expected = remote + (gitlab ? "/-/merge_requests/" : "/pull/") + pr.number;
  if (
    !account ||
    !currentProfile().id ||
    !headSha ||
    !/^([0-9a-f]{40})$/i.test(headSha) ||
    expected.toLowerCase() !== pr.url.toLowerCase() ||
    path.length < 2 ||
    (!gitlab && path.length !== 2) ||
    path.some((part) => !/^([\w.][\w.-]*)$/.test(part) || /^\.{1,2}$/.test(part))
  )
    return;
  const owner = reviewThreadOwner();
  const current = () =>
    !isAPISessionTransitioning() &&
    owner === reviewThreadOwner() &&
    (spaceWindow().spaceId ?? "") === (spaceId ?? "");
  const verify = () => {
    if (!current()) throw new Error("Reopen the original review.");
  };
  if (!current()) return;
  return {
    owner,
    gitlab,
    verify,
    current,
    target: { folder, remote, account, number: pr.number, url: pr.url, headSha },
    onInvalidate(clear: () => void) {
      const detach = onSpaceWindowSwitch(clear);
      window.addEventListener(apiSessionInvalidEvent, clear);
      return () => {
        detach();
        window.removeEventListener(apiSessionInvalidEvent, clear);
      };
    },
  };
}
