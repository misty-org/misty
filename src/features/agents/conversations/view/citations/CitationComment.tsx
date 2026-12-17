// Adapted from T3 Code apps/web/src/components/chat/{AssistantCitationCommentEditor.tsx,
// assistantCitationCommentDismissal.ts} at 3230a8a3. MIT © 2026 T3 Tools Inc. See NOTICE.
import { useRef, useState } from "react";
import { PencilLine } from "lucide-react";
import {
  Button,
  IconButton,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  Text,
  Textarea,
} from "@misty/ui";
import type { DraftQuote } from "./assistant_selection";

const maxCommentLength = 8000;

export function CitationComment({
  quote,
  annotate,
}: {
  quote: DraftQuote;
  annotate: (quote: DraftQuote, comment: string) => void;
}) {
  const input = useRef<HTMLTextAreaElement>(null);
  const [editing, setEditing] = useState<DraftQuote>();
  const [comment, setComment] = useState("");
  const tooLong = comment.length > maxCommentLength;
  const changed = comment.trim() !== (editing?.comment ?? "");
  const save = () => {
    if (editing && changed) {
      if (tooLong) {
        input.current?.focus();
        return;
      }
      annotate(editing, comment);
    }
    setEditing(undefined);
  };
  return (
    <Popover
      open={editing === quote}
      onOpenChange={(open) => {
        if (!open) return save();
        setComment(quote.comment ?? "");
        setEditing(quote);
      }}
    >
      <PopoverTrigger asChild>
        <IconButton label={quote.comment ? "Edit comment" : "Add comment"}>
          <PencilLine />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        side="top"
        aria-label="Comment on excerpt"
        data-misty-layer-portal
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          input.current?.focus();
        }}
        onEscapeKeyDown={(event) => {
          event.preventDefault();
          if (!event.isComposing && event.keyCode !== 229) setEditing(undefined);
        }}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key !== "Escape" || event.nativeEvent.isComposing || event.keyCode === 229)
            return;
          event.preventDefault();
          setEditing(undefined);
        }}
      >
        <PopoverHeader title="Comment on excerpt" close={false} />
        <PopoverBody>
          <Text size="caption" tone="muted" lines={2}>
            {quote.text}
          </Text>
          <Textarea
            ref={input}
            aria-label="Comment on selected text"
            aria-description="Enter saves your comment. Shift and Enter insert a new line."
            aria-invalid={tooLong || undefined}
            rows={3}
            className="max-h-40 resize-none"
            value={comment}
            onChange={(event) => setComment(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (
                event.key !== "Enter" ||
                event.shiftKey ||
                event.nativeEvent.isComposing ||
                event.nativeEvent.keyCode === 229
              )
                return;
              event.preventDefault();
              if (!event.repeat) save();
            }}
          />
          {tooLong && (
            <Text wrap size="caption" tone="danger" role="alert">
              Shorten your comment to 8,000 characters or fewer.
            </Text>
          )}
        </PopoverBody>
        <PopoverActions>
          <Button variant="quiet" onClick={() => setEditing(undefined)}>
            Cancel
          </Button>
          <Button variant="primary" onClick={save} disabled={tooLong || !changed}>
            {quote.comment && !comment.trim() ? "Remove comment" : "Save comment"}
          </Button>
        </PopoverActions>
      </PopoverContent>
    </Popover>
  );
}
