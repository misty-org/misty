import type { PullRequestReview } from "@misty/core/git/repositoryRequests";
import type { ForgePullRequest } from "@misty/core/git/repositoryTypes";
import {
  checkList,
  hasMergeConflict,
  mergeChoices,
  mergeMethodLabels,
  mergeWords,
  pullRequestActionExplanations,
  pullRequestActionTitles,
  type GitHubPRMergeMethod,
  type PullRequestAction,
} from "@misty-ui/shared/review";
import { ChoiceGroup, ConfirmSheet, Field, RowGroup, SwitchRow, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { askWorkspace, useAsked } from "@/state/asked";
import { useWorkspace } from "./AskedPage";

/** What a review says. `choose` is the step before, where it is picked. */
export type ReviewKind = PullRequestReview | "choose";
type Shared = { pull: ForgePullRequest; workspaceId: string; onClose: () => void };

const reviews: Record<
  PullRequestReview,
  { title: (number: number) => string; confirm: string; placeholder: string; optional?: boolean }
> = {
  approve: {
    title: (number) => `Approve #${number}`,
    confirm: "Approve",
    placeholder: "Looks good to merge…",
    optional: true,
  },
  "request-changes": {
    title: (number) => `Request changes on #${number}`,
    confirm: "Request changes",
    placeholder: "Explain the requested changes…",
  },
  comment: {
    title: (number) => `Review #${number}`,
    confirm: "Comment",
    placeholder: "Leave a comment",
  },
};
const isReview = (kind?: string): kind is PullRequestReview =>
  kind !== undefined && kind in reviews;
const isMove = (kind?: string): kind is Exclude<PullRequestAction, "merge"> =>
  kind !== undefined && kind in pullRequestActionExplanations;

/** The last thing a sheet was open for, so its words stay while it leaves. */
function useStays<T extends string>(kind: string | undefined, is: (kind?: string) => kind is T) {
  const [kept, setKept] = useState<T>();
  if (is(kind) && kind !== kept) setKept(kind);
  return { open: is(kind), kept };
}

export function ReviewSheet({ kind, pull, workspaceId, onClose }: Shared & { kind?: string }) {
  const { open, kept } = useStays(kind, isReview);
  const [body, setBody] = useState("");
  if (!kept) return null;
  const { title, confirm, placeholder, optional } = reviews[kept];
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={title(pull.number)}
      confirm={confirm}
      danger={kept === "request-changes"}
      disabled={!optional && !body.trim()}
      onConfirm={async () => {
        await askWorkspace(workspaceId, "pulls.review", {
          number: pull.number,
          event: kept,
          body: body.trim(),
        });
        setBody("");
      }}
    >
      <Field
        label={optional ? "Comment (optional)" : "Comment"}
        placeholder={placeholder}
        multiline
        value={body}
        onChangeText={setBody}
        className="max-h-48 min-h-24"
      />
    </ConfirmSheet>
  );
}

export function MoveSheet({
  move,
  pull,
  workspaceId,
  onClose,
  onMoved,
}: Shared & { move?: string; onMoved: (move: PullRequestAction) => void }) {
  const { open, kept } = useStays(move, isMove);
  if (!kept) return null;
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={`${pullRequestActionTitles[kept]}?`}
      body={pullRequestActionExplanations[kept]}
      confirm={
        kept === "close"
          ? "Close"
          : kept === "reopen"
            ? "Reopen"
            : kept === "disable-auto"
              ? "Disable"
              : kept === "draft"
                ? "Convert"
                : "Mark ready"
      }
      danger={kept === "close"}
      onConfirm={async () => {
        await askWorkspace(workspaceId, "pulls.change", { number: pull.number, change: kept });
        onMoved(kept);
      }}
    />
  );
}

export function MergeSheet({
  open,
  pull,
  workspaceId,
  onClose,
  onMerged,
}: Shared & { open: boolean; onMerged: () => void }) {
  const { computer } = useWorkspace(workspaceId);
  const options = useAsked(
    computer?.id,
    "pulls.merge.options",
    open && pull.headSha ? { workspace: workspaceId } : undefined,
  );
  const [choice, setChoice] = useState<GitHubPRMergeMethod>();
  const [auto, setAuto] = useState(false);
  const settings = options.answer ?? (options.problem ? null : undefined);
  const { methods, selected, unavailable } = mergeChoices(settings, choice);
  const reading = Boolean(pull.headSha) && settings === undefined;
  const conflict = hasMergeConflict(pull.mergeState);
  const canWait =
    !conflict &&
    !pull.autoMerge &&
    Boolean(pull.headSha || pull.url.includes("/-/merge_requests/"));
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={`Merge #${pull.number}`}
      body={[
        `${pull.headRef} → ${pull.baseRef}`,
        pull.checks?.length && checkList(pull.checks).label,
      ]
        .filter(Boolean)
        .join(" · ")}
      confirm={auto ? mergeWords.enableAuto : "Merge"}
      disabled={reading || unavailable || conflict}
      onConfirm={async () => {
        await askWorkspace(workspaceId, "pulls.merge", {
          number: pull.number,
          auto,
          headSha: pull.headSha,
          method: pull.headSha ? selected : undefined,
        });
        if (!auto) onMerged();
      }}
    >
      {reading ? (
        <Text size="meta" tone="muted" className="px-1">
          {mergeWords.reading}
        </Text>
      ) : null}
      {settings === null ? (
        <Text size="meta" tone="waiting" className="px-1">
          {mergeWords.unread}
        </Text>
      ) : null}
      {unavailable ? (
        <Text size="meta" tone="waiting" className="px-1">
          {mergeWords.noMethod}
        </Text>
      ) : pull.headSha && !reading && methods.length > 1 ? (
        <ChoiceGroup
          label="Merge method"
          value={selected}
          options={methods.map((value) => ({ value, label: mergeMethodLabels[value] }))}
          onChange={setChoice}
        />
      ) : null}
      {conflict ? (
        <Text size="meta" tone="waiting" className="px-1">
          {mergeWords.conflict}
        </Text>
      ) : null}
      {canWait ? (
        <View className="-mx-3">
          <RowGroup note={auto ? mergeWords.autoNow : undefined}>
            <SwitchRow label={mergeWords.auto} on={auto} onChange={setAuto} />
          </RowGroup>
        </View>
      ) : null}
    </ConfirmSheet>
  );
}
