import { useState } from "react";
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
  OptionSelect,
  Text,
} from "@misty-ui/desktop";
import { formatLocalTimestamp, type TimestampStyle } from "@misty/work/spaces/messageFormat";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { CreatePollDialog } from "@/features/spaces/chat/components/CreatePollDialog";
import { CreateEventDialog } from "@/features/spaces/chat/components/CreateEventDialog";
import { spacesAPI } from "@/features/spaces/api/api";

export function ComposerDialogs(props: {
  spaceId: string;
  conversationId?: string;
  threadRootId?: string;
  remindTarget?: SpaceMessage;
  onSchedule?: (sendAtIso: string) => Promise<void>;
  scheduleOpen: boolean;
  setScheduleOpen(next: boolean): void;
  scheduleAt: number | null;
  setScheduleAt(next: number | null): void;
  pollOpen: boolean;
  setPollOpen(next: boolean): void;
  pollInitialQuestion: string;
  eventOpen: boolean;
  setEventOpen(next: boolean): void;
  remindOpen: boolean;
  setRemindOpen(next: boolean): void;
  remindAt: number | null;
  setRemindAt(next: number | null): void;
  remindNote: string;
  setRemindNote(next: string): void;
  timestampOpen: boolean;
  setTimestampOpen(next: boolean): void;
  timestampMs: number | null;
  setTimestampMs(next: number | null): void;
  timestampStyle: TimestampStyle;
  setTimestampStyle(next: TimestampStyle): void;
  onInsertTimestamp(token: string): void;
}) {
  const [scheduling, setScheduling] = useState(false);
  const [savingRemind, setSavingRemind] = useState(false);

  return (
    <>
      {props.onSchedule ? (
        <Dialog open={props.scheduleOpen} onOpenChange={props.setScheduleOpen}>
          <DialogContent size="sm">
            <DialogHeader>
              <DialogTitle>Schedule message</DialogTitle>
            </DialogHeader>
            <DialogBody className="flex flex-col gap-3">
              <div className="flex flex-wrap gap-1.5">
                {[
                  { label: "In 1 hour", at: () => Date.now() + 60 * 60_000 },
                  {
                    label: "Tomorrow 9:00 AM",
                    at: () => {
                      const d = new Date();
                      d.setDate(d.getDate() + 1);
                      d.setHours(9, 0, 0, 0);
                      return d.getTime();
                    },
                  },
                  {
                    label: "Next Monday 9:00 AM",
                    at: () => {
                      const d = new Date();
                      const diff = (8 - d.getDay()) % 7 || 7;
                      d.setDate(d.getDate() + diff);
                      d.setHours(9, 0, 0, 0);
                      return d.getTime();
                    },
                  },
                ].map((preset) => (
                  <Button
                    key={preset.label}
                    type="button"
                    variant="secondary"
                    onClick={() => props.setScheduleAt(preset.at())}
                  >
                    {preset.label}
                  </Button>
                ))}
              </div>
              <Field label="Send time">
                <DateTimeField value={props.scheduleAt} onChange={props.setScheduleAt} />
              </Field>
            </DialogBody>
            <DialogFooter>
              <Button type="button" variant="quiet" onClick={() => props.setScheduleOpen(false)}>
                Cancel
              </Button>
              <Button
                type="button"
                variant="primary"
                disabled={
                  !props.scheduleAt || props.scheduleAt <= Date.now() + 15_000 || scheduling
                }
                onClick={() => {
                  if (!props.scheduleAt || !props.onSchedule) return;
                  setScheduling(true);
                  void props
                    .onSchedule(new Date(props.scheduleAt).toISOString())
                    .then(() => props.setScheduleOpen(false))
                    .finally(() => setScheduling(false));
                }}
              >
                Schedule
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      ) : null}
      <CreatePollDialog
        spaceId={props.spaceId}
        conversationId={props.conversationId}
        threadRootId={props.threadRootId}
        open={props.pollOpen}
        onOpenChange={props.setPollOpen}
        initialQuestion={props.pollInitialQuestion}
      />
      <CreateEventDialog
        spaceId={props.spaceId}
        conversationId={props.conversationId}
        open={props.eventOpen}
        onOpenChange={props.setEventOpen}
      />
      <Dialog open={props.remindOpen} onOpenChange={props.setRemindOpen}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Set reminder</DialogTitle>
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
                      props.setRemindAt(Date.now() + preset.ms);
                    } else {
                      const d = new Date();
                      d.setDate(d.getDate() + 1);
                      d.setHours(9, 0, 0, 0);
                      props.setRemindAt(d.getTime());
                    }
                  }}
                >
                  {preset.label}
                </Button>
              ))}
            </div>
            <Field label="When">
              <DateTimeField value={props.remindAt} onChange={props.setRemindAt} />
            </Field>
            <Field label="Note (optional)">
              <Input
                value={props.remindNote}
                onChange={(event) => props.setRemindNote(event.target.value)}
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
              disabled={
                !props.remindAt ||
                !props.remindTarget ||
                props.remindAt <= Date.now() + 15_000 ||
                savingRemind
              }
              onClick={() => {
                if (!props.remindAt || !props.remindTarget) return;
                setSavingRemind(true);
                void spacesAPI
                  .createReminder({
                    space_id: props.spaceId,
                    message_id: props.remindTarget.id,
                    remind_at: new Date(props.remindAt).toISOString(),
                    note: props.remindNote.trim() || undefined,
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
      <Dialog open={props.timestampOpen} onOpenChange={props.setTimestampOpen}>
        <DialogContent size="sm">
          <DialogHeader>
            <DialogTitle>Insert timestamp</DialogTitle>
          </DialogHeader>
          <DialogBody className="flex flex-col gap-3">
            <Field label="Date and time">
              <DateTimeField value={props.timestampMs} onChange={props.setTimestampMs} />
            </Field>
            <Field label="Format">
              <OptionSelect
                value={props.timestampStyle}
                onValueChange={(value) => props.setTimestampStyle(value as TimestampStyle)}
                options={[
                  { value: "f", label: "Short date and time" },
                  { value: "F", label: "Long date and time" },
                  { value: "t", label: "Short time" },
                  { value: "d", label: "Short date" },
                  { value: "D", label: "Long date" },
                  { value: "R", label: "Relative (e.g. in 2 hours)" },
                ]}
              />
            </Field>
            {props.timestampMs ? (
              <Text size="meta" tone="muted">
                {`Preview: ${formatLocalTimestamp(Math.floor(props.timestampMs / 1000), props.timestampStyle)}`}
              </Text>
            ) : null}
          </DialogBody>
          <DialogFooter>
            <Button type="button" variant="quiet" onClick={() => props.setTimestampOpen(false)}>
              Cancel
            </Button>
            <Button
              type="button"
              variant="primary"
              disabled={!props.timestampMs}
              onClick={() => {
                if (!props.timestampMs) return;
                props.onInsertTimestamp(
                  `<t:${Math.floor(props.timestampMs / 1000)}:${props.timestampStyle}>`,
                );
                props.setTimestampOpen(false);
              }}
            >
              Insert
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
