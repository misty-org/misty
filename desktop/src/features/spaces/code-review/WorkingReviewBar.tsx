import { useState } from "react";
import { MessageSquare, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  ListRow,
  MenuItem,
  notify,
} from "@misty-ui/desktop";
import { commentDraftPort } from "@/shared/lib/commentDraftPort";
import type { useReviewDraftController } from "./ReviewDraftButtons";
import type { useWorkingReview } from "./useWorkingReview";

/** The comments written on the working tree, which go to an agent all together. */
export function WorkingReviewBar({
  review,
  conversationId,
  draft,
}: {
  review: ReturnType<typeof useWorkingReview>;
  conversationId?: string;
  draft: ReturnType<typeof useReviewDraftController>;
}) {
  const [open, setOpen] = useState(false);
  const { comments } = review;
  if (!comments.length) return null;
  const count = comments.length === 1 ? "1 comment" : `${comments.length} comments`;
  const send = async () => {
    const port = conversationId ? commentDraftPort.maybe() : undefined;
    if (!conversationId || !port) {
      draft.start({ mode: "send", title: `Send ${count} to agent`, prompt: review.prompt() });
      return;
    }
    try {
      await port.insertDraft(conversationId, review.prompt(), { navigate: false });
      setOpen(false);
      review.remove(comments, `${count} added to the chat’s message`);
    } catch (error) {
      notify({ tone: "error", message: error instanceof Error ? error.message : String(error) });
    }
  };
  const clear = () => {
    setOpen(false);
    review.remove(comments, `${count} cleared`);
  };
  return (
    <div className="flex shrink-0 items-center gap-1.5 border-b px-2 py-1">
      <Button variant="quiet" size="sm" icon={MessageSquare} onClick={() => setOpen(true)}>
        {count}
      </Button>
      <div className="flex-1" />
      <Button variant="quiet" size="sm" onClick={clear}>
        Clear
      </Button>
      {conversationId || draft.canDraft ? (
        <Button variant="secondary" size="sm" onClick={() => void send()}>
          {conversationId ? "Add to chat" : "Send to agent"}
        </Button>
      ) : null}
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent size="lg" layout="scroll">
          <DialogHeader>
            <DialogTitle>Comments on your changes</DialogTitle>
          </DialogHeader>
          <DialogBody>
            {comments.map((note) => (
              <ListRow
                key={note.id}
                label={note.body}
                description={[
                  `${note.path}:${note.startLine ? `${note.startLine}-` : ""}${note.line}`,
                  review.current(note) ? "" : "the file changed since",
                ]
                  .filter(Boolean)
                  .join(", ")}
                menu={
                  <MenuItem
                    icon={Trash2}
                    label="Remove"
                    danger
                    onSelect={() => review.remove([note], "Comment removed")}
                  />
                }
              />
            ))}
          </DialogBody>
        </DialogContent>
      </Dialog>
    </div>
  );
}
