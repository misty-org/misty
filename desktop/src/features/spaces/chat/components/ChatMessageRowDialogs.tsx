import { useEffect, useState } from "react";
import {
  Button,
  DateTimeField,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { ForwardMessageDialog } from "./ChatMessageExtras";
import { ReportDialog } from "@/features/spaces/moderation/ReportDialog";
import { HandToBotDialog, MakeTaskFromMessageDialog } from "./MessageAppDialogs";

export function ChatMessageRowDialogs(props: {
  spaceId: string;
  message: SpaceMessage;
  currentUserId?: string;
  remindOpen: boolean;
  setRemindOpen(next: boolean): void;
  forwardOpen: boolean;
  setForwardOpen(next: boolean): void;
  reportOpen: boolean;
  setReportOpen(next: boolean): void;
  makeTaskOpen: boolean;
  setMakeTaskOpen(next: boolean): void;
  botDialogOpen: boolean;
  setBotDialogOpen(next: boolean): void;
}) {
  const { message } = props;
  const [remindAt, setRemindAt] = useState<number | null>(null);
  const [remindNote, setRemindNote] = useState("");
  const [savingRemind, setSavingRemind] = useState(false);

  useEffect(() => {
    if (!props.remindOpen) return;
    setRemindAt(Date.now() + 60 * 60_000);
    setRemindNote("");
  }, [props.remindOpen]);

  return (
    <>
      {props.remindOpen ? (
        <Dialog open={props.remindOpen} onOpenChange={props.setRemindOpen}>
          <DialogContent size="sm">
            <DialogHeader>
              <DialogTitle>Remind me about this message</DialogTitle>
            </DialogHeader>
            <DialogBody className="flex flex-col gap-3">
              <div className="flex flex-wrap gap-1.5">
                {[
                  { label: "15 minutes", ms: 15 * 60_000 },
                  { label: "1 hour", ms: 60 * 60_000 },
                  { label: "3 hours", ms: 3 * 60 * 60_000 },
                  { label: "Tomorrow 9 AM", ms: 0 },
                ].map((preset) => (
                  <Button
                    key={preset.label}
                    type="button"
                    variant="secondary"
                    onClick={() => {
                      if (preset.ms > 0) {
                        setRemindAt(Date.now() + preset.ms);
                      } else {
                        const d = new Date();
                        d.setDate(d.getDate() + 1);
                        d.setHours(9, 0, 0, 0);
                        setRemindAt(d.getTime());
                      }
                    }}
                  >
                    {preset.label}
                  </Button>
                ))}
              </div>
              <Field label="When">
                <DateTimeField value={remindAt} onChange={setRemindAt} />
              </Field>
              <Field label="Note (optional)">
                <Input
                  value={remindNote}
                  onChange={(event) => setRemindNote(event.target.value)}
                  maxLength={200}
                  placeholder="Follow up on this"
                />
              </Field>
            </DialogBody>
            <DialogFooter>
              <Button type="button" variant="quiet" onClick={() => props.setRemindOpen(false)}>
                Cancel
              </Button>
              <Button
                type="button"
                variant="primary"
                disabled={!remindAt || remindAt <= Date.now() + 15_000 || savingRemind}
                onClick={() => {
                  if (!remindAt) return;
                  setSavingRemind(true);
                  void spacesAPI
                    .createReminder({
                      space_id: props.spaceId,
                      message_id: message.id,
                      remind_at: new Date(remindAt).toISOString(),
                      note: remindNote.trim() || undefined,
                    })
                    .then((created) => {
                      props.setRemindOpen(false);
                      notify({
                        message: "Reminder set.",
                        action: {
                          label: "Undo",
                          onSelect: () => {
                            void spacesAPI.deleteReminder(created.id).catch(() => undefined);
                          },
                        },
                      });
                    })
                    .catch((error) => {
                      notify({
                        message: error instanceof Error ? error.message : "Could not set reminder.",
                        tone: "error",
                      });
                    })
                    .finally(() => setSavingRemind(false));
                }}
              >
                Set reminder
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      ) : null}
      {props.forwardOpen ? (
        <ForwardMessageDialog
          spaceId={props.spaceId}
          message={message}
          currentUserId={props.currentUserId}
          open={props.forwardOpen}
          onOpenChange={props.setForwardOpen}
        />
      ) : null}
      {props.reportOpen ? (
        <ReportDialog
          spaceId={props.spaceId}
          messageId={message.id}
          conversationId={message.conversation_id}
          subjectLabel={message.sender_name}
          open={props.reportOpen}
          onOpenChange={props.setReportOpen}
        />
      ) : null}
      {props.makeTaskOpen ? (
        <MakeTaskFromMessageDialog
          spaceId={props.spaceId}
          message={message}
          open={props.makeTaskOpen}
          onOpenChange={props.setMakeTaskOpen}
        />
      ) : null}
      {props.botDialogOpen ? (
        <HandToBotDialog
          spaceId={props.spaceId}
          message={message}
          currentUserId={props.currentUserId}
          open={props.botDialogOpen}
          onOpenChange={props.setBotDialogOpen}
        />
      ) : null}
    </>
  );
}
