import { useState, type FormEvent } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  OptionSelect,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { reportReasonChoices, type ReportReason } from "@misty/work/spaces/moderationApi";
import { spacesAPI } from "@/features/spaces/api/api";

export function ReportDialog({
  spaceId,
  messageId,
  userId,
  conversationId,
  subjectLabel,
  open,
  onOpenChange,
}: {
  spaceId: string;
  messageId?: string;
  userId?: string;
  conversationId?: string;
  subjectLabel: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [reason, setReason] = useState<ReportReason>("harassment");
  const [note, setNote] = useState("");
  const [submitting, setSubmitting] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (submitting) return;
    setSubmitting(true);
    try {
      const res = await spacesAPI.createReport(spaceId, {
        ...(messageId ? { message_id: messageId } : { user_id: userId }),
        ...(conversationId ? { conversation_id: conversationId } : {}),
        reason,
        note: note.trim() || undefined,
      });
      onOpenChange(false);
      setNote("");
      notify({
        message: res.created
          ? res.report.seen_by === "operator"
            ? "Report sent to server operators."
            : "Report sent to Space moderators."
          : "You already have an open report for this.",
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not send report.",
        tone: "error",
      });
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="sm">
        <form onSubmit={(event) => void submit(event)} className="contents">
          <DialogHeader>
            <DialogTitle>{messageId ? "Report message" : `Report ${subjectLabel}`}</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-4">
            <Text size="meta" tone="muted" wrap>
              {messageId
                ? `Tell Space moderators what is wrong with ${subjectLabel}'s message. Your identity stays hidden from them.`
                : `Tell Space moderators why you are reporting ${subjectLabel}. Your identity stays hidden from them.`}
            </Text>
            <Field label="Reason">
              <OptionSelect
                value={reason}
                onValueChange={(value) => setReason(value as ReportReason)}
                options={reportReasonChoices.map((item) => ({
                  value: item.value,
                  label: item.label,
                }))}
              />
            </Field>
            <Field label="Details (optional)">
              <Textarea
                rows={3}
                maxLength={1000}
                value={note}
                onChange={(event) => setNote(event.target.value)}
                placeholder="Add helpful context"
              />
            </Field>
          </DialogBody>
          <DialogFooter>
            <Button type="button" variant="quiet" onClick={() => onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" variant="danger" disabled={submitting}>
              Send report
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
