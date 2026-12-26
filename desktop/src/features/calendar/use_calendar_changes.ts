import { useRef, useState } from "react";
import type { CalendarChange, DayString } from "@misty/ui";
import type { CalendarEventRecord } from "@misty/work/calendar/calendar_types";
import { shiftDayString, type CalendarGridViewData } from "./calendar_grid_adapter";
import {
  changedFields,
  createInput,
  fieldsOf,
  movedFields,
  updateInput,
  type CalendarItemFields,
} from "./calendar_item_fields";
import {
  repeatDayOf,
  ruleWithout,
  splitFields,
  type RepeatScope,
  type SplitScope,
} from "./calendar_repeats";
import { draftId } from "./calendar_shown_items";
import { useCalendarStore } from "./calendar_store";
import type { CalendarPageProps, CalendarTask, CalendarTaskDates } from "./calendar_tasks";
import { failed } from "./CalendarSidePanel";
import { newId, type CalendarDraft } from "./use_calendar_draft";

/** Whether a drag pulled one end of an item, and didn't move all of it. */
const resizes = (moved: CalendarChange) => moved.kind === "shift" && moved.startBy !== moved.endBy;

/** Everything that changes what is on the calendar. */
export function useCalendarChanges({
  timezone,
  grid,
  record,
  writing,
  setPressedId,
  close,
  onPlaceTask,
  onDone,
}: {
  timezone: string;
  grid: CalendarGridViewData;
  /** The open item. */
  record: CalendarEventRecord | null;
  writing: CalendarDraft;
  setPressedId(id: string): void;
  close(): void;
} & Pick<CalendarPageProps, "onPlaceTask" | "onDone">) {
  const events = useCalendarStore((state) => state.events);
  const createEvent = useCalendarStore((state) => state.createEvent);
  const patchEvent = useCalendarStore((state) => state.patchEvent);
  const splitEvent = useCalendarStore((state) => state.splitEvent);
  const toggleSessionComplete = useCalendarStore((state) => state.toggleSessionComplete);
  const trashEvent = useCalendarStore((state) => state.trashEvent);
  const restoreEvent = useCalendarStore((state) => state.restoreEvent);
  const selectEvent = useCalendarStore((state) => state.selectEvent);
  const { draft, setDraft, setMadeId, savedId } = writing;
  // The dragged item as it was, in case the calendar turns to days that don't have it.
  const held = useRef<{ item: CalendarEventRecord; day: DayString | null } | null>(null);
  // A change to a repeating item, waiting to hear how much of it is meant.
  const [asked, setAsked] = useState<{
    item: CalendarEventRecord;
    day: DayString;
    verb: "Move" | "Change" | "Delete";
    onPick: (scope: RepeatScope) => void;
  } | null>(null);

  const change = (patch: Partial<CalendarItemFields>) => {
    if (draft) {
      setDraft((item) => item && { id: item.id, fields: changedFields(item.fields, patch) });
      return;
    }
    if (!record) return;
    const fields = fieldsOf(record, timezone);
    if (patch.kind && patch.kind !== record.kind) {
      // The server keeps an item's kind, so a new one of the other kind takes its place.
      trashEvent(record.id).catch(failed);
      setMadeId("");
      setDraft({ id: newId(), fields: changedFields(fields, patch) });
      return;
    }
    const input = updateInput(fields, changedFields(fields, patch), timezone);
    if (Object.keys(input).length) patchEvent(record.id, input).catch(failed);
  };
  const duplicate = (item: CalendarEventRecord) => {
    const id = newId();
    createEvent({ ...createInput(fieldsOf(item, timezone), timezone), id }).catch(failed);
    setMadeId("");
    setPressedId("");
    selectEvent(id);
  };
  /**
   * Takes one repeat, or it and every later one, out of a repeating item as an item of its own,
   * with `edit` made to it. What was open stays open as the new item.
   */
  const split = (
    item: CalendarEventRecord,
    from: DayString,
    scope: SplitScope,
    message: string,
    edit = (fields: CalendarItemFields) => fields,
  ) => {
    const id = newId();
    const own = {
      ...createInput(edit(splitFields(item, from, scope, timezone)), timezone),
      id,
      source_site: item.source_site,
      linked_due_id: item.linked_due_id,
      linked_task_id: item.linked_task_id,
      attached_page_id: item.attached_page_id,
      estimated_minutes: item.estimated_minutes,
    };
    const left = ruleWithout(item.recurrence, from, scope, timezone);
    splitEvent(item, left, own).catch(failed);
    if (record?.id === item.id) {
      setMadeId("");
      setPressedId("");
      selectEvent(id);
    }
    onDone(message, async () => {
      await Promise.all([
        trashEvent(id),
        patchEvent(item.id, { recurrence: item.recurrence }, item),
      ]);
    });
    return id;
  };
  const removeAll = (item: CalendarEventRecord) =>
    trashEvent(item.id).then(
      () => onDone(`Deleted ${item.title}`, () => restoreEvent(item.id)),
      failed,
    );
  const remove = (item: CalendarEventRecord, from: DayString | null) => {
    if (!from) {
      void removeAll(item);
      return;
    }
    setAsked({
      item,
      day: from,
      verb: "Delete",
      onPick: (scope) => {
        if (scope === "all") {
          void removeAll(item);
          return;
        }
        const left = ruleWithout(item.recurrence, from, scope, timezone);
        patchEvent(item.id, { recurrence: left }, item).catch(failed);
        close();
        onDone(`Deleted ${scope === "one" ? "one" : "later repeats"} of ${item.title}`, () =>
          patchEvent(item.id, { recurrence: item.recurrence }, item),
        );
      },
    });
  };
  /** Checks an item off, only the one repeat of an item that has several. */
  const complete = (item: CalendarEventRecord, completed: boolean, on: DayString | null) => {
    const id = completed && on ? split(item, on, "one", `Completed ${item.title}`) : item.id;
    toggleSessionComplete(id, completed).catch(failed);
  };
  const moveTask = (task: CalendarTask, daysBy: number) => {
    if (!task.due || !daysBy) return;
    const was: CalendarTaskDates = { due: task.due, start: task.start };
    const place = (dates: CalendarTaskDates) => onPlaceTask(task.id, dates);
    place({
      due: shiftDayString(task.due, daysBy),
      start: task.start && shiftDayString(task.start, daysBy),
    }).catch(failed);
    onDone(`Moved ${task.key}`, () => place(was));
  };

  const move = (item: CalendarEventRecord, moved: CalendarChange) => {
    const before = fieldsOf(item, timezone);
    const after = movedFields(before, moved);
    const input = updateInput(before, after, timezone);
    if (!Object.keys(input).length) return;
    patchEvent(item.id, input, item).catch(failed);
    onDone(`${resizes(moved) ? "Changed" : "Moved"} ${item.title}`, () =>
      patchEvent(item.id, updateInput(after, before, timezone), item),
    );
  };
  const reschedule = (moved: CalendarChange) => {
    if (moved.id === draftId) {
      // It can have saved itself while it was held.
      const made = draft ? undefined : events.find((item) => item.id === savedId.current);
      if (made) move(made, moved);
      else setDraft((item) => item && { id: item.id, fields: movedFields(item.fields, moved) });
      return;
    }
    const task = grid.taskByDueId[moved.id];
    if (task) {
      if (moved.kind === "shift") moveTask(task, Math.round(moved.startBy / (24 * 60)));
      return;
    }
    if (!held.current) return;
    const { item: seen, day: from } = held.current;
    const item = events.find((other) => other.id === seen.id) ?? seen;
    if (!from) {
      move(item, moved);
      return;
    }
    setAsked({
      item,
      day: from,
      verb: resizes(moved) ? "Change" : "Move",
      onPick: (scope) => {
        if (scope === "all") move(item, moved);
        else
          split(item, from, scope, `${resizes(moved) ? "Changed" : "Moved"} ${item.title}`, (own) =>
            movedFields(own, moved),
          );
      },
    });
  };

  const hold = (gridId: string) => {
    const eventId = grid.eventIdByGridId[gridId];
    const item = events.find((other) => other.id === eventId);
    held.current = item ? { item, day: repeatDayOf(item, gridId, timezone) } : null;
  };
  return { change, duplicate, split, remove, complete, reschedule, hold, asked, setAsked };
}
