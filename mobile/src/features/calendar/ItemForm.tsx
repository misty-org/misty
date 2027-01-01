import type { CalendarEventRecord, CalendarItemKind } from "@misty/core/calendar/calendarTypes";
import { wallTimeOf, wallTimeToIso } from "@misty/core/calendar/weekLayout";
import {
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  Field,
  GroupRow,
  Notice,
  RowGroup,
  Stepper,
  TimeGrid,
  type DayString,
} from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useCalendar } from "@/state/calendarStore";
import { DayChoices } from "@/features/tasks/fields/DayChoices";
import { useCalendarTimezone } from "./dayPlan";
import { dayWords, kindWords, repeatWords, type Repeats } from "./words";

type Form = {
  kind: CalendarItemKind;
  title: string;
  day: string;
  start: string;
  end: string;
  due: string;
  minutes: number;
  repeats: Repeats;
  note: string;
  movedNote: string;
};
type Picker = "day" | "start" | "end" | "due";

const formOf = (day: string, timezone: string, event?: CalendarEventRecord): Form => {
  const at = event?.start_at ?? event?.due_at;
  const clock = (iso: string | null | undefined, otherwise: string) =>
    iso ? wallTimeOf(iso, timezone).clock : otherwise;
  return {
    kind: event?.kind ?? "work_session",
    title: event?.title ?? "",
    day: at ? wallTimeOf(at, timezone).day : day,
    start: clock(event?.start_at, "10:00"),
    end: clock(event?.end_at, "11:00"),
    due: clock(event?.due_at, "17:00"),
    minutes: event?.estimated_minutes || 60,
    repeats: event?.recurrence.freq ?? "none",
    note: event?.note ?? "",
    movedNote: event?.moved_note ?? "",
  };
};

/** Adds something to the calendar, or changes what is there. */
export function ItemForm({
  open,
  day,
  event,
  onClose,
}: {
  open: boolean;
  /** The day a new item starts on. */ day: string;
  event?: CalendarEventRecord;
  onClose: () => void;
}) {
  const timezone = useCalendarTimezone();
  const createEvent = useCalendar((state) => state.createEvent);
  const updateEvent = useCalendar((state) => state.updateEvent);
  const [form, setForm] = useState(() => formOf(day, timezone, event));
  const [picker, setPicker] = useState<Picker>();
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setForm(formOf(day, timezone, event));
      setPicker(undefined);
      setProblem(undefined);
    }
  }
  const change = (edit: Partial<Form>) => setForm((now) => ({ ...now, ...edit }));
  const toggle = (which: Picker) => setPicker((now) => (now === which ? undefined : which));
  const dueItem = form.kind === "due_item";

  const save = () =>
    run("save", async () => {
      if (!dueItem && form.end <= form.start) throw new Error("End time must be after start time.");
      const at = (clock: string) => wallTimeToIso(form.day, clock, timezone);
      const times = dueItem
        ? { due_at: at(form.due) }
        : { start_at: at(form.start), end_at: at(form.end) };
      // A finer rule made elsewhere stays, unless how often it repeats is changed here.
      const recurrence =
        form.repeats === (event?.recurrence.freq ?? "none")
          ? event?.recurrence
          : form.repeats === "none"
            ? {}
            : {
                freq: form.repeats,
                interval: 1,
                ...(event?.recurrence.skip ? { skip: event.recurrence.skip } : {}),
              };
      const said = {
        title: form.title.trim(),
        ...times,
        ...(recurrence ? { recurrence } : {}),
        ...(dueItem ? { estimated_minutes: form.minutes } : {}),
        note: form.note.trim(),
      };
      if (event)
        await updateEvent(event.id, {
          ...said,
          ...(form.kind === "work_session" ? { moved_note: form.movedNote.trim() } : {}),
        });
      else await createEvent({ kind: form.kind, all_day: false, ...said });
      onClose();
    });

  const time = (which: "start" | "end" | "due", label: string) => (
    <>
      <GroupRow label={label} value={form[which]} onPress={() => toggle(which)} />
      {picker === which ? (
        <View className="py-2">
          <TimeGrid value={form[which]} onPick={(clock) => change({ [which]: clock })} />
        </View>
      ) : null}
    </>
  );

  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title={event ? "Edit calendar item" : "Add to calendar"}
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button
            size="lg"
            variant="quiet"
            label="Cancel"
            disabled={Boolean(doing)}
            onPress={onClose}
          />
          <Button
            size="lg"
            variant="primary"
            label={event ? "Save changes" : "Add item"}
            busy={Boolean(doing)}
            disabled={!form.title.trim()}
            onPress={() => void save()}
          />
        </ButtonPair>
      }
    >
      <View className="gap-4 pb-3">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        <View className="gap-3 px-3">
          {event ? null : (
            <ChoiceGroup
              label="Item type"
              value={form.kind}
              onChange={(kind) => {
                setPicker(undefined);
                change({ kind });
              }}
              options={(["work_session", "event", "due_item"] as const).map((value) => ({
                value,
                label: kindWords[value],
              }))}
            />
          )}
          <Field
            label="Title"
            value={form.title}
            maxLength={256}
            onChangeText={(title) => change({ title })}
            placeholder={dueItem ? "Lab report due" : "Focus block"}
          />
        </View>
        <RowGroup note={`Times are in ${timezone}.`}>
          <GroupRow label="Date" value={dayWords(form.day)} onPress={() => toggle("day")} />
          {picker === "day" ? (
            <DayChoices
              value={form.day as DayString}
              onPick={(next) => {
                change({ day: next });
                setPicker(undefined);
              }}
            />
          ) : null}
          {dueItem ? time("due", "Due time") : null}
          {dueItem ? null : time("start", "Start time")}
          {dueItem ? null : time("end", "End time")}
        </RowGroup>
        {dueItem ? (
          <Stepper
            label="Estimated work, in minutes"
            value={form.minutes}
            min={15}
            max={600}
            step={15}
            onChange={(minutes) => change({ minutes })}
          />
        ) : null}
        <View className="gap-3 px-3">
          <ChoiceGroup
            label="Repeats"
            value={form.repeats}
            onChange={(repeats) => change({ repeats })}
            options={(Object.keys(repeatWords) as Repeats[]).map((value) => ({
              value,
              label: value === "none" ? "Never" : repeatWords[value],
            }))}
          />
          {event && form.kind === "work_session" ? (
            <Field
              label="Moved note"
              value={form.movedNote}
              onChangeText={(movedNote) => change({ movedNote })}
              placeholder="Moved from Tuesday morning"
            />
          ) : null}
          <Field
            multiline
            label="Note"
            value={form.note}
            onChangeText={(note) => change({ note })}
            placeholder="Optional notes"
            className="min-h-20"
          />
        </View>
      </View>
    </BottomSheet>
  );
}
