import { describe, expect, it } from "vitest";
import { parseIcsRrule, parseIcsText, unfoldIcsLines } from "./ics_parser";

describe("ics_parser", () => {
  it("unfolds folded RFC-5545 lines", () => {
    const lines = unfoldIcsLines("SUMMARY:Weekly\r\n  Sync\r\nLOCATION:Room 1");
    expect(lines).toEqual(["SUMMARY:Weekly Sync", "LOCATION:Room 1"]);
  });

  it("parses VEVENTs with RRULE recurrences, EXDATE skips, all-day events, and timezones", () => {
    const ics = [
      "BEGIN:VCALENDAR",
      "VERSION:2.0",
      "BEGIN:VEVENT",
      "UID:ev-1@example.com",
      "SUMMARY:Team Standup",
      "DTSTART;TZID=America/Los_Angeles:20270105T090000",
      "DTEND;TZID=America/Los_Angeles:20270105T093000",
      "RRULE:FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,WE,FR;UNTIL=20270601T000000Z",
      "EXDATE;VALUE=DATE:20270118",
      "LOCATION:HQ",
      "DESCRIPTION:Daily check-in\\nBring updates",
      "END:VEVENT",
      "BEGIN:VEVENT",
      "UID:ev-2@example.com",
      "SUMMARY:Launch Day",
      "DTSTART;VALUE=DATE:20270210",
      "DTEND;VALUE=DATE:20270211",
      "END:VEVENT",
      "END:VCALENDAR",
    ].join("\r\n");

    const events = parseIcsText(ics, "America/Los_Angeles");
    expect(events).toHaveLength(2);
    expect(events[0]?.title).toBe("Team Standup");
    expect(events[0]?.allDay).toBe(false);
    expect(events[0]?.timezone).toBe("America/Los_Angeles");
    expect(events[0]?.recurrence?.freq).toBe("weekly");
    expect(events[0]?.recurrence?.skip).toEqual(["2027-01-18"]);
    expect(events[0]?.note).toContain("Bring updates");

    expect(events[1]?.title).toBe("Launch Day");
    expect(events[1]?.allDay).toBe(true);
    expect(events[1]?.startAt).toBe("2027-02-10T00:00:00.000Z");
  });

  it("parses RRULE intervals and counts", () => {
    const rule = parseIcsRrule("FREQ=MONTHLY;INTERVAL=2;COUNT=6", "UTC");
    expect(rule?.freq).toBe("monthly");
    expect(rule?.interval).toBe(2);
  });
});
