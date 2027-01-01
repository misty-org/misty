import { useState } from "react";
import type { CalendarChange, DayString } from "@misty-ui/desktop";
import type { CalendarEventRecord } from "@misty/core/calendar/calendarTypes";
import type { CalendarGridViewData } from "./calendarGridAdapter";
import {
  createInput,
  fieldsOf,
  movedFields,
  pastedFields,
  updateInput,
  type CalendarItemFields,
} from "./calendarItemFields";
import type { CalendarPlace } from "./calendarPoint";
import { repeatDayOf, ruleWithout, splitFields } from "./calendarRepeats";
import { useCalendarStore } from "./calendarStore";
import type { CalendarPageProps } from "./calendarTasks";
import { failed } from "./CalendarSidePanel";
import { newId } from "./useCalendarDraft";

/** An item on the calendar, and the day of the repeat that was picked when it has several. */
type Picked = { item: CalendarEventRecord; day: DayString | null };

// Every tab of the calendar pastes what was copied in any of them.
let copied: CalendarItemFields[] = [];
export const hasCopied = () => copied.length > 0;

const named = (items: readonly { title: string }[]) =>
  items.length === 1 ? items[0]!.title : `${items.length} items`;

/** The items picked on the calendar, and what is done to all of them at once. */
export function useCalendarPicked({
  timezone,
  grid,
  openId,
  remove,
  close,
  onDone,
}: {
  timezone: string;
  grid: CalendarGridViewData;
  /** The open item's block, which the keys are for while nothing is picked. */
  openId: string;
  /** Deletes one item, asking first how much of a repeating one is meant. */
  remove(item: CalendarEventRecord, day: DayString | null): void;
  close(): void;
} & Pick<CalendarPageProps, "onDone">) {
  const events = useCalendarStore((state) => state.events);
  const createEvent = useCalendarStore((state) => state.createEvent);
  const patchEvent = useCalendarStore((state) => state.patchEvent);
  const trashEvent = useCalendarStore((state) => state.trashEvent);
  const restoreEvent = useCalendarStore((state) => state.restoreEvent);
  const [chosen, setChosen] = useState<readonly string[]>([]);
  // One that was deleted, or that is on other days than those shown, isn't picked any more.
  const ids = chosen.filter((id) => grid.eventIdByGridId[id]);

  const itemsOf = (gridIds: readonly string[]): Picked[] => {
    const seen = new Set<string>();
    return gridIds.flatMap((gridId) => {
      const item = events.find((other) => other.id === grid.eventIdByGridId[gridId]);
      if (!item) return [];
      const day = repeatDayOf(item, gridId, timezone);
      // One that runs over midnight has a block on each of its days.
      const key = `${item.id} ${day}`;
      if (seen.has(key)) return [];
      seen.add(key);
      return [{ item, day }];
    });
  };
  const inHand = itemsOf(ids.length ? ids : [openId]);

  const toggle = (gridId: string) => {
    if (!grid.eventIdByGridId[gridId]) return;
    const now = ids.length || !grid.eventIdByGridId[openId] ? ids : [openId];
    setChosen(now.includes(gridId) ? now.filter((id) => id !== gridId) : [...now, gridId]);
  };

  /** A repeat stands for itself, so a copy of it doesn't repeat. */
  const fieldsOfEach = (items: readonly Picked[]) =>
    items.map(({ item, day }) => ({
      ...(day ? splitFields(item, day, "one", timezone) : fieldsOf(item, timezone)),
      recurrence: {},
    }));

  const add = (all: readonly CalendarItemFields[], done: string) => {
    if (!all.length) return;
    const made = all.map((fields) => ({ ...createInput(fields, timezone), id: newId() }));
    for (const input of made) createEvent(input).catch(failed);
    onDone(`${done} ${named(all)}`, () => Promise.all(made.map(({ id }) => trashEvent(id))));
  };

  const copy = (items = inHand) => {
    copied = fieldsOfEach(items);
  };
  const paste = ({ day, minute }: CalendarPlace) =>
    add(pastedFields(copied, day, minute), "Pasted");
  const duplicate = (items = inHand) => add(fieldsOfEach(items), "Duplicated");

  const removeAll = (items = inHand) => {
    const [only] = items;
    if (!only) return;
    setChosen([]);
    if (items.length === 1) {
      remove(only.item, only.day);
      return;
    }
    close();
    // Several repeats of one item are taken out of it together.
    const rules = new Map<string, Pick<Picked, "item"> & { days: DayString[] }>();
    const whole: CalendarEventRecord[] = [];
    for (const { item, day } of items) {
      if (!day) whole.push(item);
      else rules.set(item.id, { item, days: [...(rules.get(item.id)?.days ?? []), day] });
    }
    for (const item of whole) trashEvent(item.id).catch(failed);
    for (const { item, days } of rules.values()) {
      const recurrence = days.reduce(
        (rule, day) => ruleWithout(rule, day, "one", timezone),
        item.recurrence,
      );
      patchEvent(item.id, { recurrence }, item).catch(failed);
    }
    onDone(`Deleted ${items.length} items`, () =>
      Promise.all([
        ...whole.map((item) => restoreEvent(item.id)),
        ...[...rules.values()].map(({ item }) =>
          patchEvent(item.id, { recurrence: item.recurrence }, item),
        ),
      ]),
    );
  };

  const cut = (items = inHand) => {
    copy(items);
    removeAll(items);
  };

  /** Gives items a color, all the repeats of one that has several. 0 is the color of its kind. */
  const recolor = (color: number, items = inHand) => {
    const changed = [...new Map(items.map(({ item }) => [item.id, item])).values()].filter(
      (item) => item.color !== color,
    );
    if (!changed.length) return;
    for (const item of changed) patchEvent(item.id, { color }, item).catch(failed);
    onDone(`Changed the color of ${named(changed)}`, () =>
      Promise.all(changed.map((item) => patchEvent(item.id, { color: item.color }, item))),
    );
  };

  /**
   * Moves everything picked along with the one that is dragged. Says whether it did: a drag of
   * something else, one that pulls an edge, and one with a repeating item in it go one by one.
   */
  const moveTogether = (moved: CalendarChange): boolean => {
    if (moved.kind !== "shift" || moved.startBy !== moved.endBy) return false;
    if (ids.length < 2 || !ids.includes(moved.id)) return false;
    const items = itemsOf(ids);
    if (items.some(({ day }) => day)) return false;
    const wholeDays = moved.startBy % (24 * 60) === 0;
    const steps = items.flatMap(({ item }) => {
      const before = fieldsOf(item, timezone);
      const whole = before.allDay || before.kind === "due_item";
      // What takes whole days only follows by whole days.
      if (whole && !wholeDays) return [];
      const after = movedFields(before, moved);
      return [
        {
          item,
          there: updateInput(before, after, timezone),
          back: updateInput(after, before, timezone),
        },
      ];
    });
    for (const { item, there } of steps) patchEvent(item.id, there, item).catch(failed);
    onDone(`Moved ${steps.length} items`, () =>
      Promise.all(steps.map(({ item, back }) => patchEvent(item.id, back, item))),
    );
    return true;
  };

  return {
    ids,
    inHand,
    setChosen,
    toggle,
    itemsOf,
    copy,
    cut,
    paste,
    duplicate,
    removeAll,
    recolor,
    moveTogether,
  };
}

export type CalendarPicked = ReturnType<typeof useCalendarPicked>;
