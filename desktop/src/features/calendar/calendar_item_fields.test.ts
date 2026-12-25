import { describe, expect, it } from "vitest";
import { changedFields, createInput, draftFields, updateInput } from "./calendar_item_fields";

const draft = { ...draftFields("2026-03-03", 10 * 60), title: "Focus" };

describe("calendar item fields", () => {
  it("takes the times typed as the calendar's, wherever this computer is", () => {
    expect(createInput(draft, "Asia/Tokyo")).toMatchObject({
      start_at: "2026-03-03T01:00:00.000Z",
      end_at: "2026-03-03T02:00:00.000Z",
    });
  });

  it("carries the end along with the start, over midnight too", () => {
    expect(changedFields(draft, { start: "23:30" })).toMatchObject({
      day: "2026-03-03",
      lastDay: "2026-03-04",
      end: "00:30",
    });
  });

  it("puts an end before the start on the next day", () => {
    expect(changedFields(draft, { end: "09:00" })).toMatchObject({ lastDay: "2026-03-04" });
  });

  it("ends an all-day item at the midnight after its last day", () => {
    expect(createInput(changedFields(draft, { allDay: true }), "UTC")).toMatchObject({
      all_day: true,
      start_at: "2026-03-03T00:00:00.000Z",
      end_at: "2026-03-04T00:00:00.000Z",
    });
  });

  it("sends only what a change touched", () => {
    expect(updateInput(draft, changedFields(draft, { note: "Bring notes" }), "UTC")).toEqual({
      note: "Bring notes",
    });
  });
});
