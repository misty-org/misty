import { Badge, SectionHeading, Surface, Text, type ForgeKind } from "@misty-ui/desktop";
import { relativeTime } from "@misty/work/git/forgeWords";
import type { ForgePrReviewComment } from "@/features/agents/projectRepository";
import { ForgeMarkdown, ForgeUserAvatar } from "./ForgeVisuals";
import { ReviewDraftButtons } from "./ReviewDraftButtons";

export function PullRequestDescriptionSection({
  number,
  body,
  open,
  onOpenChange,
  canDraft,
  disabled,
  onQuote,
  onSend,
}: {
  number: number;
  body?: string | null;
  open: boolean;
  onOpenChange(value: boolean): void;
  canDraft: boolean;
  disabled?: boolean;
  onQuote(): void;
  onSend(): void;
}) {
  return (
    <div className="flex shrink-0 flex-col gap-2">
      <SectionHeading title="Description" kind="label" open={open} onOpenChange={onOpenChange} />
      {open ? (
        body?.trim() ? (
          <>
            <ForgeMarkdown text={body} />
            {canDraft ? (
              <div className="flex items-center justify-end">
                <ReviewDraftButtons
                  itemLabel={`pull request #${number} description`}
                  disabled={disabled}
                  onQuote={onQuote}
                  onSend={onSend}
                />
              </div>
            ) : null}
          </>
        ) : (
          <Text size="meta" tone="muted">
            No description provided.
          </Text>
        )
      ) : null}
    </div>
  );
}

export function PullRequestActivitySection({
  comments,
  forge,
  open,
  onOpenChange,
  canDraft,
  disabled,
  onQuoteComment,
  onSendComment,
}: {
  comments: readonly ForgePrReviewComment[];
  forge: ForgeKind;
  open: boolean;
  onOpenChange(value: boolean): void;
  canDraft: boolean;
  disabled?: boolean;
  onQuoteComment(comment: ForgePrReviewComment): void;
  onSendComment(comment: ForgePrReviewComment): void;
}) {
  return (
    <div className="flex shrink-0 flex-col gap-3">
      <SectionHeading
        title="Activity"
        count={comments.length || undefined}
        kind="label"
        open={open}
        onOpenChange={onOpenChange}
      />
      {open ? (
        comments.length > 0 ? (
          <div className="flex shrink-0 flex-col gap-3">
            {comments.map((comment) => {
              const targetLabel = comment.path
                ? `comment by ${comment.author} on ${comment.path}`
                : `comment by ${comment.author}`;
              return (
                <Surface
                  key={comment.id}
                  tone="faint"
                  edge="hairline"
                  radius="xl"
                  className="flex min-w-0 flex-col gap-2 p-3"
                >
                  <div className="flex min-w-0 flex-col gap-1 @md:flex-row @md:items-center @md:justify-between">
                    <div className="flex min-w-0 items-center gap-2">
                      <ForgeUserAvatar login={comment.author} forge={forge} size="xs" />
                      <Text size="meta" weight="medium" tone="bright">
                        {comment.author}
                      </Text>
                      {comment.createdAt ? (
                        <Text size="caption" tone="muted">
                          {relativeTime(comment.createdAt)}
                        </Text>
                      ) : null}
                    </div>
                    {comment.path ? (
                      <Badge variant="secondary" className="min-w-0 max-w-full shrink">
                        <Text full>
                          {comment.line ? `${comment.path}:${comment.line}` : comment.path}
                        </Text>
                      </Badge>
                    ) : null}
                  </div>
                  <div className="pl-7">
                    <ForgeMarkdown text={comment.body} />
                  </div>
                  {canDraft && comment.body.trim() ? (
                    <div className="flex items-center justify-end">
                      <ReviewDraftButtons
                        itemLabel={targetLabel}
                        disabled={disabled}
                        onQuote={() => onQuoteComment(comment)}
                        onSend={() => onSendComment(comment)}
                      />
                    </div>
                  ) : null}
                </Surface>
              );
            })}
          </div>
        ) : (
          <Text size="meta" tone="muted">
            No comments or reviews yet.
          </Text>
        )
      ) : null}
    </div>
  );
}
