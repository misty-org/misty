import { SourceDraftAction } from "./SourceDraftAction";
import { useState } from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogFooter,
  DialogBody,
  Field,
  Input,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty/ui";
import { formatForgeError } from "@misty/work/git/forge_words";
import { repositoryForgeAPI } from "@/features/agents/project_repository";

export type ReviewType = "approve" | "request-changes";
export function PullRequestReviewDialog({
  number,
  reviewDialog,
  setReviewDialog,
  actionBusy,
  reviewBody,
  setReviewBody,
  submitReview,
}: {
  number?: number;
  reviewDialog: ReviewType | null;
  setReviewDialog(value: ReviewType | null): void;
  actionBusy: boolean;
  reviewBody: string;
  setReviewBody(value: string): void;
  submitReview(): void;
}) {
  return (
    <Dialog
      open={reviewDialog !== null}
      onOpenChange={(open) => !actionBusy && !open && setReviewDialog(null)}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>
            {reviewDialog === "approve"
              ? `Approve #${number ?? ""}`
              : `Request changes on #${number ?? ""}`}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <Field label={reviewDialog === "approve" ? "Comment (optional)" : "Comment"}>
            <Textarea
              rows={4}
              autoFocus
              placeholder={
                reviewDialog === "approve"
                  ? "Looks good to merge…"
                  : "Explain the requested changes…"
              }
              value={reviewBody}
              disabled={actionBusy}
              onChange={(event) => setReviewBody(event.target.value)}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={actionBusy} onClick={() => setReviewDialog(null)}>
            Cancel
          </Button>
          <Button
            variant={reviewDialog === "approve" ? "primary" : "danger"}
            disabled={actionBusy || (reviewDialog === "request-changes" && !reviewBody.trim())}
            onClick={() => void submitReview()}
          >
            {reviewDialog === "approve" ? "Approve" : "Request changes"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function NewPullRequestDialog({
  spaceId,
  draftByDefault = false,
  checkout,
  repoLabel,
  defaultBranch,
  creatingPr,
  setCreatingPr,
  onCreated,
}: {
  spaceId?: string;
  draftByDefault?: boolean;
  checkout: string;
  repoLabel: string;
  defaultBranch: string;
  creatingPr: boolean;
  setCreatingPr(open: boolean): void;
  onCreated(): Promise<void> | undefined;
}) {
  const [newTitle, setNewTitle] = useState("");
  const [newBody, setNewBody] = useState("");
  const [newBase, setNewBase] = useState(defaultBranch);
  const [draftChoice, setNewDraft] = useState<boolean>();
  const newDraft = draftChoice ?? draftByDefault;
  const [submittingPr, setSubmittingPr] = useState(false);

  const submitNewPr = async () => {
    if (!newTitle.trim() || submittingPr) return;
    setSubmittingPr(true);
    try {
      await repositoryForgeAPI.createPullRequest(
        checkout,
        newTitle.trim(),
        newBody.trim(),
        newBase.trim() || undefined,
        newDraft,
      );
      setNewTitle("");
      setNewBody("");
      setNewDraft(undefined);
      setCreatingPr(false);
      notify({ message: "Pull request created." });
      await onCreated();
    } catch (cause) {
      notify({
        message: formatForgeError(cause, "Couldn't create pull request."),
        tone: "error",
      });
    } finally {
      setSubmittingPr(false);
    }
  };

  return (
    <Dialog open={creatingPr} onOpenChange={(open) => !submittingPr && setCreatingPr(open)}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>
            {repoLabel ? `New pull request in ${repoLabel}` : "New pull request"}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <Field label="Title">
            <Input
              autoFocus
              placeholder="Pull request title"
              value={newTitle}
              disabled={submittingPr}
              onChange={(event) => setNewTitle(event.target.value)}
            />
          </Field>
          <Field label="Base branch">
            <Input
              placeholder={defaultBranch || "main"}
              value={newBase}
              disabled={submittingPr}
              onChange={(event) => setNewBase(event.target.value)}
            />
          </Field>
          <Field label="Description">
            <Textarea
              rows={4}
              placeholder="Describe your changes…"
              value={newBody}
              disabled={submittingPr}
              onChange={(event) => setNewBody(event.target.value)}
            />
          </Field>
          {spaceId && (
            <SourceDraftAction
              spaceId={spaceId}
              context={{ kind: "request", base: newBase }}
              onOpened={() => setCreatingPr(false)}
              disabled={submittingPr}
            />
          )}
          <label className="flex items-center gap-2 pt-1">
            <Switch
              disabled={submittingPr}
              checked={newDraft}
              onCheckedChange={setNewDraft}
              aria-label="Create as draft"
            />
            <Text size="meta" tone="muted">
              Create as draft
            </Text>
          </label>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={submittingPr} onClick={() => setCreatingPr(false)}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={submittingPr || !newTitle.trim()}
            onClick={() => void submitNewPr()}
          >
            Create pull request
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
