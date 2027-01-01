import { useEffect, useState } from "react";
import type { SpaceMessage } from "@features/spaces/api/dto/entities";
import { ForwardMessageDialog } from "./ChatMessageExtras";
import { ReportDialog } from "@features/spaces/moderation/ReportDialog";
import { HandToBotDialog, MakeTaskFromMessageDialog } from "./MessageAppDialogs";
import { ReminderDialog } from "./ReminderDialog";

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

  useEffect(() => {
    if (!props.remindOpen) return;
    setRemindAt(Date.now() + 60 * 60_000);
    setRemindNote("");
  }, [props.remindOpen]);

  return (
    <>
      {props.remindOpen ? (
        <ReminderDialog
          title="Remind me about this message"
          spaceId={props.spaceId}
          messageId={message.id}
          open={props.remindOpen}
          onOpenChange={props.setRemindOpen}
          at={remindAt}
          onAt={setRemindAt}
          note={remindNote}
          onNote={setRemindNote}
        />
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
