import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  RowGroupStack,
} from "@misty-ui/desktop";
import { PullRequestControls } from "./PullRequestControls";
import { RepositoryFixesSection } from "./RepositoryFixesSection";
import { useReviewChat } from "./useReview";

/** A chat's pull request, and what its repository starts new ones with. */
export function PullRequestDialog({
  open,
  threadId,
  repositoryName,
  onClose,
}: {
  open: boolean;
  threadId: string;
  repositoryName: string;
  onClose(): void;
}) {
  const chat = useReviewChat(open ? threadId : undefined);
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Pull request and commits</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            <PullRequestControls threadId={threadId} />
            {chat && !chat.refused ? (
              <RepositoryFixesSection where={chat.target} host={chat.host} name={repositoryName} />
            ) : null}
          </RowGroupStack>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
