import { useEffect, useMemo, useState } from "react";
import { AlertTriangle, BookOpen, FileText } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ListRow,
  OptionSelect,
  RowGroupSection,
  SectionHeading,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import type { BotJobRecord } from "@misty/work/bots/bot_job_types";
import {
  detectProofMismatch,
  factBadge,
  formatDurationSeconds,
} from "@misty/work/bots/bot_job_words";
import { createPagesApi } from "@misty/work/pages/pages_api";
import type { OwnerPageRecord } from "@misty/work/pages/page_types";
import { apiRequest } from "@/api/client/request";
import { spaceRequest, useSpacesStore } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { formatDollarsCents } from "@/desktop/shell/DesktopLayout/workbench/bot_card_draft";
import { extractBotCodeReview, type BotCodeReviewData } from "./bot_code_review";
import { BotCodeReviewCard } from "./BotCodeReviewCard";

export function BotJobReportCard({
  job,
  onNeedAction,
  onReplyPosted,
  onPushBranch,
  onOpenDraftPr,
}: {
  job: BotJobRecord;
  onNeedAction?: (item: {
    label: string;
    action_kind: string;
    target_id?: string;
    url?: string;
  }) => void;
  onReplyPosted?: (replyId: string) => void;
  onPushBranch?: (branch: string, job: BotJobRecord, review: BotCodeReviewData) => Promise<void>;
  onOpenDraftPr?: (branch: string, job: BotJobRecord, review: BotCodeReviewData) => Promise<void>;
}) {
  const report = job.report;
  const spaces = useSpacesStore((state) => state.spaces);
  const [pages, setPages] = useState<OwnerPageRecord[]>([]);
  const [openPage, setOpenPage] = useState<OwnerPageRecord | null>(null);
  const [libraryTargetPage, setLibraryTargetPage] = useState<OwnerPageRecord | null>(null);
  const [librarySpaceId, setLibrarySpaceId] = useState("");
  const [editingReplyId, setEditingReplyId] = useState<string | null>(null);
  const [replyDrafts, setReplyDrafts] = useState<Record<string, string>>({});
  const [droppedReplies, setDroppedReplies] = useState<Record<string, boolean>>({});
  const [postedReplies, setPostedReplies] = useState<Record<string, boolean>>({});
  const [busyKey, setBusyKey] = useState<string | null>(null);

  const attachedIdsKey = (report?.attached_page_ids ?? []).join(",");

  useEffect(() => {
    const ids = report?.attached_page_ids ?? [];
    if (ids.length === 0) {
      setPages([]);
      return;
    }
    let active = true;
    const pagesApi = createPagesApi(apiRequest);
    void Promise.all(ids.map((id) => pagesApi.get(id).catch(() => null))).then((loaded) => {
      if (active) setPages(loaded.filter((item): item is OwnerPageRecord => Boolean(item)));
    });
    return () => {
      active = false;
    };
  }, [attachedIdsKey, report?.attached_page_ids]);

  const mismatch = useMemo(() => detectProofMismatch(job), [job]);
  const codeReview = useMemo(() => extractBotCodeReview(job), [job]);

  if (!report) return null;

  const facts = report.proof.length > 0 ? report.proof : job.recorded_facts;
  const costLabel = formatDollarsCents(report.cost_cents);
  const visibleReplies = (report.suggested_replies ?? []).filter((r) => !droppedReplies[r.id]);

  async function handlePostReply(
    reply: NonNullable<NonNullable<typeof report>["suggested_replies"]>[number],
  ) {
    const text = (replyDrafts[reply.id] ?? reply.text).trim();
    if (!text) return;
    setBusyKey(`reply:${reply.id}`);
    try {
      const path = reply.channel_id
        ? `/spaces/${encodeURIComponent(reply.space_id)}/conversations/${encodeURIComponent(reply.channel_id)}/messages`
        : `/spaces/${encodeURIComponent(reply.space_id)}/messages`;
      await spaceRequest(path, {
        method: "POST",
        body: JSON.stringify({
          content: [{ type: "text", text }],
          ...(reply.reply_to_message_id ? { thread_root_id: reply.reply_to_message_id } : {}),
        }),
      });
      setPostedReplies((prev) => ({ ...prev, [reply.id]: true }));
      setEditingReplyId(null);
      onReplyPosted?.(reply.id);
      notify({ message: "Posted reply to Space as you." });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  async function handleAddToLibrary() {
    if (!libraryTargetPage || !librarySpaceId) return;
    setBusyKey(`page:${libraryTargetPage.id}`);
    try {
      await createPagesApi(apiRequest).addToLibrary(libraryTargetPage.id, {
        space_id: librarySpaceId,
        name: libraryTargetPage.title,
      });
      notify({ message: `Added "${libraryTargetPage.title}" to Space Library.` });
      setLibraryTargetPage(null);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setBusyKey(null);
    }
  }

  return (
    <>
      <Surface
        tone="card"
        edge="hairline"
        radius="xl"
        data-testid={`bot-job-report-${job.id}`}
        className="flex flex-col gap-4 p-4"
      >
        {mismatch ? (
          <Surface
            tone="card"
            edge="hairline"
            state="waiting"
            radius="lg"
            role="alert"
            data-testid="bot-report-proof-mismatch"
            className="flex items-start gap-2.5 p-3"
          >
            <AlertTriangle aria-hidden="true" />
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <Text size="meta" weight="semibold" tone="waiting">
                Proof mismatch
              </Text>
              <Text size="meta" tone="waiting" wrap>
                {mismatch}
              </Text>
            </div>
          </Surface>
        ) : null}

        <div className="flex flex-col gap-1.5">
          <SectionHeading title="Done" />
          <Text size="body" wrap>
            {report.done}
          </Text>
        </div>

        <div className="flex flex-col gap-1.5">
          <SectionHeading title="Proof" />
          {facts.length === 0 ? (
            <Text size="meta" tone="muted">
              No recorded checks.
            </Text>
          ) : (
            <RowGroupSection>
              {facts.map((fact, idx) => {
                const badge = factBadge(fact);
                return (
                  <ListRow
                    key={`${fact.at}-${idx}`}
                    label={fact.summary}
                    trailing={
                      <Badge tone={badge.tone} variant={badge.tone ? undefined : "outline"}>
                        {badge.label}
                      </Badge>
                    }
                  />
                );
              })}
            </RowGroupSection>
          )}
        </div>

        {codeReview ? (
          <BotCodeReviewCard
            job={job}
            branch={codeReview.branch}
            patch={codeReview.patch}
            onPushBranch={
              onPushBranch ? (branch) => onPushBranch(branch, job, codeReview) : undefined
            }
            onOpenDraftPr={
              onOpenDraftPr ? (branch) => onOpenDraftPr(branch, job, codeReview) : undefined
            }
          />
        ) : null}

        {report.skipped.length > 0 ? (
          <div className="flex flex-col gap-1.5">
            <SectionHeading title="Skipped" />
            <RowGroupSection>
              {report.skipped.map((item, idx) => (
                <ListRow key={`${item.step}-${idx}`} label={item.step} description={item.reason} />
              ))}
            </RowGroupSection>
          </div>
        ) : null}

        {report.needs_you.length > 0 ? (
          <div className="flex flex-col gap-1.5">
            <SectionHeading title="Needs you" />
            <div className="flex flex-col gap-2">
              {report.needs_you.map((item, idx) => (
                <Surface
                  key={`${item.label}-${idx}`}
                  tone="faint"
                  radius="lg"
                  className="flex items-center justify-between gap-3 px-3 py-2"
                >
                  <Text size="meta" wrap>
                    {item.label}
                  </Text>
                  {onNeedAction ? (
                    <Button size="sm" variant="secondary" onClick={() => onNeedAction(item)}>
                      Review
                    </Button>
                  ) : null}
                </Surface>
              ))}
            </div>
          </div>
        ) : null}

        {pages.length > 0 ? (
          <div className="flex flex-col gap-1.5">
            <SectionHeading title="Private pages" />
            <div className="flex flex-col gap-2">
              {pages.map((page) => (
                <Surface
                  key={page.id}
                  tone="faint"
                  radius="lg"
                  className="flex items-center justify-between gap-2 px-3 py-2"
                >
                  <Text size="meta" weight="medium" className="min-w-0 flex-1">
                    {page.title}
                  </Text>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <Button
                      size="sm"
                      variant="quiet"
                      icon={FileText}
                      onClick={() => setOpenPage(page)}
                    >
                      Open
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      icon={BookOpen}
                      onClick={() => {
                        setLibraryTargetPage(page);
                        setLibrarySpaceId(spaces[0]?.id ?? "");
                      }}
                    >
                      Add to Library
                    </Button>
                  </div>
                </Surface>
              ))}
            </div>
          </div>
        ) : null}

        {visibleReplies.length > 0 ? (
          <div className="flex flex-col gap-2">
            <SectionHeading title="Suggested Space replies" />
            {visibleReplies.map((reply) => {
              const isPosted = Boolean(reply.posted || postedReplies[reply.id]);
              const isEditing = editingReplyId === reply.id;
              const body = replyDrafts[reply.id] ?? reply.text;
              const isBusy = busyKey === `reply:${reply.id}`;
              return (
                <Surface
                  key={reply.id}
                  tone="faint"
                  edge="hairline"
                  radius="lg"
                  data-testid={`suggested-reply-${reply.id}`}
                  className="flex flex-col gap-2 p-3"
                >
                  {isEditing ? (
                    <Textarea
                      aria-label="Edit suggested Space reply"
                      rows={3}
                      value={body}
                      onChange={(e) =>
                        setReplyDrafts((prev) => ({ ...prev, [reply.id]: e.target.value }))
                      }
                    />
                  ) : (
                    <Text size="body" wrap>
                      {body}
                    </Text>
                  )}
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-1.5">
                      {!isPosted ? (
                        <>
                          <Button
                            size="sm"
                            variant="quiet"
                            disabled={isBusy}
                            onClick={() =>
                              setDroppedReplies((prev) => ({ ...prev, [reply.id]: true }))
                            }
                          >
                            Drop
                          </Button>
                          <Button
                            size="sm"
                            variant="secondary"
                            disabled={isBusy}
                            onClick={() => setEditingReplyId(isEditing ? null : reply.id)}
                          >
                            {isEditing ? "Preview" : "Edit"}
                          </Button>
                        </>
                      ) : (
                        <Badge tone="green">Posted as you</Badge>
                      )}
                    </div>
                    {!isPosted ? (
                      <Button
                        size="sm"
                        variant="primary"
                        disabled={isBusy || !body.trim()}
                        onClick={() => void handlePostReply(reply)}
                      >
                        Post
                      </Button>
                    ) : null}
                  </div>
                </Surface>
              );
            })}
          </div>
        ) : null}

        <div className="flex items-center justify-between gap-3 pt-1">
          <Text size="meta" tone="muted">
            {`Working time: ${formatDurationSeconds(report.working_seconds)}`}
          </Text>
          {costLabel ? (
            <Text size="meta" tone="muted">
              {`Estimated cost: ${costLabel}`}
            </Text>
          ) : null}
        </div>
      </Surface>

      <Dialog open={Boolean(openPage)} onOpenChange={(next) => !next && setOpenPage(null)}>
        {openPage ? (
          <DialogContent size="md" layout="scroll">
            <DialogHeader>
              <DialogTitle>{openPage.title}</DialogTitle>
            </DialogHeader>
            <DialogBody className="flex flex-col gap-3">
              <Text size="body" wrap>
                {openPage.body}
              </Text>
            </DialogBody>
            <DialogFooter className="flex items-center justify-between gap-2">
              <Button variant="secondary" onClick={() => setOpenPage(null)}>
                Close
              </Button>
              <Button
                variant="primary"
                onClick={() => {
                  setLibraryTargetPage(openPage);
                  setLibrarySpaceId(spaces[0]?.id ?? "");
                  setOpenPage(null);
                }}
              >
                Add to Library
              </Button>
            </DialogFooter>
          </DialogContent>
        ) : null}
      </Dialog>

      <Dialog
        open={Boolean(libraryTargetPage)}
        onOpenChange={(next) => !next && setLibraryTargetPage(null)}
      >
        {libraryTargetPage ? (
          <DialogContent size="sm">
            <DialogHeader>
              <DialogTitle>Add page to Space Library</DialogTitle>
            </DialogHeader>
            <DialogBody className="flex flex-col gap-3">
              <Text size="meta" tone="muted" wrap>
                {`Share "${libraryTargetPage.title}" explicitly into one Space Library.`}
              </Text>
              <OptionSelect
                aria-label="Target Space"
                value={librarySpaceId}
                options={spaces.map((space) => ({
                  value: space.id,
                  label: space.name || space.id,
                }))}
                onValueChange={setLibrarySpaceId}
              />
            </DialogBody>
            <DialogFooter className="flex items-center justify-between gap-2">
              <Button variant="secondary" onClick={() => setLibraryTargetPage(null)}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={!librarySpaceId || busyKey === `page:${libraryTargetPage.id}`}
                onClick={() => void handleAddToLibrary()}
              >
                Add to Library
              </Button>
            </DialogFooter>
          </DialogContent>
        ) : null}
      </Dialog>
    </>
  );
}
