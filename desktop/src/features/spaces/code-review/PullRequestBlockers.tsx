import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { ExternalLink, Quote } from "lucide-react";
import {
  Badge,
  Button,
  IconButton,
  ListRow,
  RowGroup,
  SectionHeading,
  Text,
  notify,
} from "@misty/ui";
import {
  buildAllBlockersPrompt,
  buildBlockerPrompt,
  derivePullRequestBlockers,
  type PullRequestBlocker,
  type PullRequestBlockerThread,
} from "@misty/work/git/pr_blockers";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import type { ForgePullRequest } from "@/features/agents/project_repository";
import { currentProfile, spaceWindow } from "@/features/app-windows";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { workDraftPort } from "@/shared/lib/work_draft_port";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { useProjectRepositoryStore } from "./project_repository_store";
import { WorkDraftDialog } from "@/features/spaces/tasks/WorkDraftDialog";
import { readLastDraftTarget } from "@/features/spaces/tasks/work_draft_preference";

interface DraftOwner {
  account: string;
  profile: string;
  generation: number;
  spaceId: string;
}

interface PendingDraft {
  title: string;
  prompt: string;
  mode: "send" | "quote";
  owner: DraftOwner;
}

function matchOwnedCheckout(
  explicit: string | undefined,
  repoLabel: string,
  account: string,
  profile: string,
  spaceId: string,
): string | undefined {
  if (explicit) return explicit;
  if (!account || !spaceId) return undefined;
  const store = useProjectRepositoryStore.getState();
  if (!store.owns(account, spaceId, profile)) return undefined;
  const repoTail = repoLabel.split("/").filter(Boolean).pop()?.toLowerCase();
  if (!repoTail) return undefined;
  const matches = [
    ...new Set(
      Object.values(store.byProjectId).filter((folder) => {
        const clean = folder.replace(/[\\/]+$/, "");
        const base = clean.split(/[\\/]/).filter(Boolean).pop()?.toLowerCase();
        return base === repoTail;
      }),
    ),
  ];
  return matches.length === 1 ? matches[0] : undefined;
}

export function PullRequestBlockers({
  pr,
  repoLabel,
  checkout,
  spaceId,
  threads,
  disabled,
  onActive,
}: {
  pr: ForgePullRequest;
  repoLabel: string;
  checkout?: string;
  spaceId?: string;
  threads?: readonly PullRequestBlockerThread[];
  disabled: boolean;
  onActive(active: boolean): void;
}) {
  const [open, setOpen] = useState(true);
  const [pending, setPending] = useState<PendingDraft>();
  const live = useRef(false);

  const summary = useMemo(() => derivePullRequestBlockers(pr, threads), [pr, threads]);
  const canDraft = Boolean(workDraftPort.maybe());

  useLayoutEffect(() => {
    if (!pending) return;
    onActive(true);
    return () => onActive(false);
  }, [pending, onActive]);

  useLayoutEffect(() => {
    live.current = !disabled;
    return () => {
      live.current = false;
    };
  }, [disabled]);

  if (!summary.isOpen) return null;

  const actionable = summary.items.filter((item) => item.actionable);

  const captureOwner = (): DraftOwner => ({
    account: readAPIAccountId(),
    profile: currentProfile().id,
    generation: readAPISessionGeneration(),
    spaceId: spaceId ?? spaceWindow().spaceId ?? "",
  });

  const verifyOwner = (owner: DraftOwner) => {
    if (
      !live.current ||
      !owner.profile ||
      isAPISessionTransitioning() ||
      readAPIAccountId() !== owner.account ||
      readAPISessionGeneration() !== owner.generation ||
      currentProfile().id !== owner.profile ||
      (owner.spaceId && (spaceWindow().spaceId ?? "") !== owner.spaceId)
    ) {
      throw Error("Reopen this review in the original Space.");
    }
  };

  const startSingleDraft = (blocker: PullRequestBlocker, mode: "send" | "quote" = "send") => {
    const owner = captureOwner();
    try {
      verifyOwner(owner);
      const prompt = buildBlockerPrompt(pr, blocker);
      if (mode === "quote") {
        const port = workDraftPort.maybe();
        const rememberedId = readLastDraftTarget(owner.spaceId);
        if (port?.append && rememberedId) {
          const match = port.targets().find((item) => item.id === rememberedId);
          if (match) {
            try {
              const resolved = port.append(match.id, prompt);
              const route = port.route?.(
                typeof resolved === "string" && resolved ? resolved : match.id,
              );
              notify({
                message: `Added quote to ${match.name}.`,
                ...(route
                  ? { action: { label: "Open", onSelect: () => requestOpenRoute(route) } }
                  : {}),
              });
              return;
            } catch {
              // Fall through to picker dialog if the remembered target is no longer open.
            }
          }
        }
      }
      setPending({
        title:
          mode === "quote"
            ? `Quote blocker on #${pr.number}`
            : `Send blocker on #${pr.number} to agent`,
        prompt,
        mode,
        owner,
      });
    } catch {
      notify({ tone: "error", message: "Reopen this review in the original Space." });
    }
  };

  const startAllDraft = () => {
    if (!actionable.length) return;
    const owner = captureOwner();
    try {
      verifyOwner(owner);
      setPending({
        title: `Send all blockers on #${pr.number} to agent`,
        prompt: buildAllBlockersPrompt(pr, actionable),
        mode: "send",
        owner,
      });
    } catch {
      notify({ tone: "error", message: "Reopen this review in the original Space." });
    }
  };

  const resolvedCheckout = pending
    ? matchOwnedCheckout(
        checkout,
        repoLabel,
        pending.owner.account,
        pending.owner.profile,
        pending.owner.spaceId,
      )
    : checkout;

  return (
    <section aria-label="Pull request blockers" className="flex min-w-0 shrink-0 flex-col gap-2">
      <SectionHeading
        title="Blockers"
        count={summary.items.length || undefined}
        kind="label"
        open={open}
        onOpenChange={setOpen}
        action={
          canDraft && actionable.length > 1
            ? {
                label: "Send all blockers to agent",
                showLabel: true,
                disabled,
                onSelect: startAllDraft,
              }
            : undefined
        }
      />
      {open ? (
        summary.items.length === 0 ? (
          <RowGroup>
            <div className="flex min-w-0 items-center justify-between gap-2 px-2 py-1.5">
              <div className="flex min-w-0 flex-1 flex-col">
                <Text size="control" weight="medium" tone="bright" full>
                  Nothing blocking
                </Text>
                {summary.calmFacts.length > 0 ? (
                  <Text size="meta" tone="muted" full>
                    {summary.calmFacts.join(", ")}
                  </Text>
                ) : null}
              </div>
              <Badge tone="green">Clear</Badge>
            </div>
          </RowGroup>
        ) : (
          <RowGroup as="ul">
            {summary.items.map((blocker) => {
              const detailsUrl = blocker.detailsUrl;
              const canSend = blocker.actionable && canDraft;
              return (
                <li key={blocker.id} className="min-w-0">
                  <ListRow
                    label={blocker.title}
                    description={blocker.detail}
                    badge={<Badge tone={blocker.badgeTone}>{blocker.badgeLabel}</Badge>}
                    onOpen={
                      detailsUrl
                        ? () => void openExternalLink(detailsUrl)
                        : canSend
                          ? () => startSingleDraft(blocker)
                          : undefined
                    }
                    trailing={
                      detailsUrl || canSend ? (
                        <>
                          {detailsUrl ? (
                            <IconButton
                              label={`Open details for ${blocker.title}`}
                              onClick={() => void openExternalLink(detailsUrl)}
                            >
                              <ExternalLink />
                            </IconButton>
                          ) : null}
                          {canSend ? (
                            <>
                              <Button
                                size="sm"
                                variant="quiet"
                                icon={Quote}
                                disabled={disabled}
                                aria-label={`Quote blocker: ${blocker.title}`}
                                onClick={() => startSingleDraft(blocker, "quote")}
                              >
                                Quote
                              </Button>
                              <Button
                                size="sm"
                                variant="secondary"
                                disabled={disabled}
                                aria-label={`Send to agent: ${blocker.title}`}
                                onClick={() => startSingleDraft(blocker, "send")}
                              >
                                Send to agent
                              </Button>
                            </>
                          ) : null}
                        </>
                      ) : undefined
                    }
                  />
                </li>
              );
            })}
          </RowGroup>
        )
      ) : null}
      {pending ? (
        <WorkDraftDialog
          title={pending.title}
          spaceId={pending.owner.spaceId}
          checkout={resolvedCheckout}
          repoLabel={repoLabel}
          branch={pr.headRef}
          mode={pending.mode}
          prompt={pending.prompt}
          checkOwner={() => verifyOwner(pending.owner)}
          onClose={() => setPending(undefined)}
        />
      ) : null}
    </section>
  );
}
