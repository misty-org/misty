import { useEffect, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  OptionSelect,
  Stepper,
  Textarea,
  type DayString,
} from "@misty/ui";
import type {
  CalendarEventRecord,
  CalendarItemKind,
  CalendarRecurrence,
} from "@misty/work/calendar/calendar_types";
import { wallTimeOf, wallTimeToIso } from "@misty/work/calendar/week_layout";
import type { CreateCalendarEventInput, UpdateCalendarEventInput } from "./api/calendar_api";
import { errorText } from "@/shared/lib/format";

export function CalendarEventDialog(props: {
  open: boolean;
  defaultDay: DayString;
  /** The calendar's, which times are typed and shown in. */
  timezone: string;
  editingEvent: CalendarEventRecord | null;
  saving: boolean;
  onClose: () => void;
  onCreate: (input: CreateCalendarEventInput) => Promise<void>;
  onUpdate: (eventId: string, input: UpdateCalendarEventInput) => Promise<void>;
}) {
  const { editingEvent, defaultDay, timezone } = props;
  const [kind, setKind] = useState<CalendarItemKind>("work_session");
  const [title, setTitle] = useState("");
  const [day, setDay] = useState<string>(defaultDay);
  const [startTime, setStartTime] = useState("10:00");
  const [endTime, setEndTime] = useState("11:00");
  const [dueTime, setDueTime] = useState("17:00");
  const [estimatedMinutes, setEstimatedMinutes] = useState(60);
  const [freq, setFreq] = useState<"none" | "daily" | "weekly" | "monthly">("none");
  const [note, setNote] = useState("");
  const [movedNote, setMovedNote] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    if (!props.open) return;
    if (editingEvent) {
      const clock = (iso: string | null, otherwise: string) =>
        iso ? wallTimeOf(iso, timezone).clock : otherwise;
      const at = editingEvent.start_at ?? editingEvent.due_at;
      setKind(editingEvent.kind);
      setTitle(editingEvent.title);
      setDay(at ? wallTimeOf(at, timezone).day : defaultDay);
      setStartTime(clock(editingEvent.start_at, "10:00"));
      setEndTime(clock(editingEvent.end_at, "11:00"));
      setDueTime(clock(editingEvent.due_at, "17:00"));
      setEstimatedMinutes(editingEvent.estimated_minutes || 60);
      setFreq(editingEvent.recurrence?.freq ?? "none");
      setNote(editingEvent.note || "");
      setMovedNote(editingEvent.moved_note || "");
    } else {
      setKind("work_session");
      setTitle("");
      setDay(defaultDay);
      setStartTime("10:00");
      setEndTime("11:00");
      setDueTime("17:00");
      setEstimatedMinutes(60);
      setFreq("none");
      setNote("");
      setMovedNote("");
    }
    setError("");
  }, [props.open, editingEvent, defaultDay, timezone]);

  const submit = async () => {
    const cleanTitle = title.trim();
    if (!cleanTitle) {
      setError("Give this item a title.");
      return;
    }
    if (!day) {
      setError("Pick a date.");
      return;
    }
    if (kind !== "due_item" && endTime <= startTime) {
      setError("End time must be after start time.");
      return;
    }
    const recurrence: CalendarRecurrence = freq === "none" ? {} : { freq, interval: 1 };
    const startAt = kind === "due_item" ? null : wallTimeToIso(day, startTime, timezone);
    const endAt = kind === "due_item" ? null : wallTimeToIso(day, endTime, timezone);
    const dueAt = kind === "due_item" ? wallTimeToIso(day, dueTime, timezone) : null;

    setError("");
    try {
      if (editingEvent) {
        await props.onUpdate(editingEvent.id, {
          title: cleanTitle,
          start_at: startAt,
          end_at: endAt,
          due_at: dueAt,
          recurrence,
          estimated_minutes: kind === "due_item" ? estimatedMinutes : undefined,
          note: note.trim(),
          moved_note: movedNote.trim(),
          revision: editingEvent.revision,
        });
      } else {
        await props.onCreate({
          kind,
          title: cleanTitle,
          start_at: startAt,
          end_at: endAt,
          due_at: dueAt,
          all_day: false,
          recurrence,
          estimated_minutes: kind === "due_item" ? estimatedMinutes : 0,
          note: note.trim(),
        });
      }
      props.onClose();
    } catch (reason) {
      setError(errorText(reason));
    }
  };

  return (
    <Dialog open={props.open} onOpenChange={(open) => !open && !props.saving && props.onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>{editingEvent ? "Edit calendar item" : "Add to calendar"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          {!editingEvent ? (
            <ChoiceGroup
              label="Item type"
              fill
              value={kind}
              onChange={setKind}
              options={[
                { value: "work_session", label: "Work session" },
                { value: "event", label: "Event" },
                { value: "due_item", label: "Due item" },
              ]}
            />
          ) : null}

          <Field label="Title">
            <Input
              value={title}
              placeholder={kind === "due_item" ? "Lab report due" : "Focus block"}
              disabled={props.saving}
              onChange={(event) => {
                setTitle(event.target.value);
                setError("");
              }}
            />
          </Field>

          <Field label="Date">
            <Input
              type="date"
              value={day}
              disabled={props.saving}
              onChange={(event) => setDay(event.target.value)}
            />
          </Field>

          {kind === "due_item" ? (
            <div className="grid grid-cols-2 gap-3">
              <Field label="Due time">
                <Input
                  type="time"
                  value={dueTime}
                  disabled={props.saving}
                  onChange={(event) => setDueTime(event.target.value)}
                />
              </Field>
              <Field label="Estimated work">
                <Stepper
                  label="Estimated work"
                  value={estimatedMinutes}
                  min={15}
                  max={600}
                  step={15}
                  unit="min"
                  disabled={props.saving}
                  onChange={setEstimatedMinutes}
                />
              </Field>
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-3">
              <Field label="Start time">
                <Input
                  type="time"
                  value={startTime}
                  disabled={props.saving}
                  onChange={(event) => setStartTime(event.target.value)}
                />
              </Field>
              <Field label="End time">
                <Input
                  type="time"
                  value={endTime}
                  disabled={props.saving}
                  onChange={(event) => setEndTime(event.target.value)}
                />
              </Field>
            </div>
          )}

          <Field label="Repeats">
            <OptionSelect
              aria-label="Repeats"
              value={freq}
              disabled={props.saving}
              onValueChange={(value) => setFreq(value as "none" | "daily" | "weekly" | "monthly")}
              options={[
                { value: "none", label: "Does not repeat" },
                { value: "daily", label: "Daily" },
                { value: "weekly", label: "Weekly" },
                { value: "monthly", label: "Monthly" },
              ]}
            />
          </Field>

          {editingEvent && kind === "work_session" ? (
            <Field label="Moved note">
              <Input
                value={movedNote}
                placeholder="Moved from Tuesday morning"
                disabled={props.saving}
                onChange={(event) => setMovedNote(event.target.value)}
              />
            </Field>
          ) : null}

          <Field label="Note">
            <Textarea
              value={note}
              placeholder="Optional notes"
              disabled={props.saving}
              onChange={(event) => setNote(event.target.value)}
              className="min-h-20 resize-none"
            />
          </Field>

          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={props.saving} onClick={props.onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={props.saving || !title.trim()}
            onClick={() => void submit()}
          >
            {editingEvent ? "Save changes" : "Add item"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
