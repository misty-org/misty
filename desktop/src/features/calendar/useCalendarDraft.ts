import { useEffect, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { createInput, type CalendarItemFields } from "./calendarItemFields";
import { useCalendarStore } from "./calendarStore";
import { SAVE_AFTER } from "./CalendarItemEditor";
import { failed } from "./CalendarSidePanel";

/** A new item that isn't saved yet, under the id it is saved with. */
type Draft = {
  id: string;
  fields: CalendarItemFields;
  /** It couldn't be saved, so it waits for the next change to it. */
  failed?: boolean;
};

export const newId = () => `cal_${crypto.randomUUID()}`;

/** The new item being written, which saves itself. */
export function useCalendarDraft(timezone: string) {
  const createEvent = useCalendarStore((state) => state.createEvent);
  const selectEvent = useCalendarStore((state) => state.selectEvent);
  const [draft, setDraft] = useState<Draft | null>(null);
  // The item that was made in the panel that is still open, whose kind can still be changed.
  const [madeId, setMadeId] = useState("");
  const savedId = useRef("");
  /** Saves a new item. One with nothing written in it is let go. */
  const saveDraft = (item: Draft) => {
    const { title, link, location, note } = item.fields;
    if (![title, link, location, note].some((text) => text.trim())) return;
    if (savedId.current === item.id) return;
    savedId.current = item.id;
    const named = { ...item.fields, title: title.trim() || "New item" };
    createEvent({ ...createInput(named, timezone), id: item.id }).catch((reason: unknown) => {
      if (savedId.current === item.id) savedId.current = "";
      if (!item.failed) {
        failed(reason);
        setDraft((open) => open ?? { ...item, failed: true });
        return;
      }
      // It was closed without being saved, so it only comes back when it is asked for.
      notify({
        message: `${named.title} wasn't saved`,
        tone: "error",
        action: {
          label: "Try again",
          onSelect: () => setDraft({ id: item.id, fields: item.fields }),
        },
      });
    });
  };
  const leaveDraft = () => {
    if (draft) saveDraft(draft);
    setDraft(null);
    setMadeId("");
  };

  // A new item saves itself once it has a title and typing pauses, and stays open.
  const latest = useRef({ draft, saveDraft });
  latest.current = { draft, saveDraft };
  useEffect(() => {
    if (!draft || draft.failed || !draft.fields.title.trim()) return;
    const timer = setTimeout(() => {
      latest.current.saveDraft(draft);
      selectEvent(draft.id);
      setMadeId(draft.id);
      setDraft(null);
    }, SAVE_AFTER);
    return () => clearTimeout(timer);
  }, [draft, selectEvent]);
  // Leaving the calendar keeps what was being written.
  useEffect(
    () => () => {
      const { draft: open, saveDraft: save } = latest.current;
      if (open) save(open);
    },
    [],
  );

  return { draft, setDraft, madeId, setMadeId, savedId, leaveDraft };
}

export type CalendarDraft = ReturnType<typeof useCalendarDraft>;
