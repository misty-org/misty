import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { CalendarEventRecord } from "@misty/work/calendar/calendar_types";
import { CalendarEventDialog } from "./CalendarEventDialog";

afterEach(cleanup);

const open = (editingEvent: CalendarEventRecord | null) => {
  const onCreate = vi.fn().mockResolvedValue(undefined);
  render(
    <CalendarEventDialog
      open
      defaultDay="2026-03-03"
      timezone="Asia/Tokyo"
      editingEvent={editingEvent}
      saving={false}
      onClose={() => {}}
      onCreate={onCreate}
      onUpdate={vi.fn()}
    />,
  );
  return onCreate;
};

it("takes the times typed as the calendar's, wherever this computer is", async () => {
  const onCreate = open(null);
  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Focus" } });
  fireEvent.click(screen.getByRole("button", { name: /^(Add|Save|Create)/ }));
  await waitFor(() =>
    expect(onCreate).toHaveBeenCalledWith(
      expect.objectContaining({
        start_at: "2026-03-03T01:00:00.000Z",
        end_at: "2026-03-03T02:00:00.000Z",
      }),
    ),
  );
});

it("asks for a date instead of failing without one", () => {
  const onCreate = open(null);
  fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Focus" } });
  fireEvent.change(screen.getByLabelText("Date"), { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: /^(Add|Save|Create)/ }));
  expect(screen.getByText("Pick a date.")).toBeTruthy();
  expect(onCreate).not.toHaveBeenCalled();
});
