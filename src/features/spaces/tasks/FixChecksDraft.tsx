// Adapted from Orca github-item-dialog/inspect-pull-request/checks-tab-actions.ts.
// MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
import { useLayoutEffect, useRef, useState } from "react";
import { Button, notify } from "@misty/ui";
import { currentProfile, spaceWindow } from "@/features/app-windows";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { repositoryForgeAPI, type ForgePullRequest } from "@/features/agents/project_repository";
import { ReviewAgentDraft } from "./ReviewAgentDraft";
import { buildFixBrokenChecksPrompt, checkFixTarget } from "./check_fix_prompt";

type Props = {
  checkout: string;
  spaceId: string;
  remote: string;
  pr: ForgePullRequest;
  disabled: boolean;
  onActive(active: boolean): void;
};

export function FixChecksDraft(props: Props) {
  const target = checkFixTarget(props.pr, props.remote);
  if (!target || !props.spaceId || !props.checkout) return null;
  return (
    <ScopedAction
      key={JSON.stringify([props.checkout, props.spaceId, target.signature])}
      {...props}
      target={target}
    />
  );
}

function ScopedAction({
  checkout,
  spaceId,
  target,
  disabled,
  onActive,
}: Props & {
  target: NonNullable<ReturnType<typeof checkFixTarget>>;
}) {
  const [owner] = useState(() => ({
    account: readAPIAccountId(),
    profile: currentProfile().id,
    generation: readAPISessionGeneration(),
  }));
  const [open, setOpen] = useState(false);
  const live = useRef(false);
  useLayoutEffect(() => {
    if (!open) return;
    onActive(true);
    return () => onActive(false);
  }, [open, onActive]);
  useLayoutEffect(() => {
    live.current = !disabled;
    return () => {
      live.current = false;
    };
  }, [disabled]);
  const checkOwner = () => {
    if (
      !live.current ||
      !owner.account ||
      !owner.profile ||
      isAPISessionTransitioning() ||
      readAPIAccountId() !== owner.account ||
      readAPISessionGeneration() !== owner.generation ||
      currentProfile().id !== owner.profile ||
      spaceWindow().spaceId !== spaceId
    )
      throw Error("Reopen this review in the original Space.");
  };
  const beforeOpen = async () => {
    const { number, url, remote } = target;
    // trackerPullRequest pins the request to the approved checkout, its origin
    // and the open PR, including rows beyond the first page. Never use the list
    // as proof that a request is still open at this revision.
    const fresh = await repositoryForgeAPI
      .trackerPullRequest(owner.account, checkout, remote, "open", { number, url })
      .catch(() => {
        throw Error("Couldn’t verify this pull request. Check access and refresh the review.");
      });
    if (checkFixTarget(fresh, remote)?.signature !== target.signature)
      throw Error(
        "The pull request or failed checks changed. Refresh the review before opening a draft.",
      );
  };
  return (
    <>
      <Button
        variant="secondary"
        size="sm"
        disabled={disabled}
        onClick={() => {
          try {
            checkOwner();
            setOpen(true);
          } catch {
            notify({ tone: "error", message: "Reopen this review in the original Space." });
          }
        }}
      >
        Draft check fix
      </Button>
      {open && (
        <ReviewAgentDraft
          title={"Draft a fix for checks on #" + target.number}
          spaceId={spaceId}
          prompt={buildFixBrokenChecksPrompt(target)}
          checkOwner={checkOwner}
          beforeOpen={beforeOpen}
          onClose={() => setOpen(false)}
        />
      )}
    </>
  );
}
