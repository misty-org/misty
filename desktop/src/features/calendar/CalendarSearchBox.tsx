import type { RefObject } from "react";
import { SearchField, parseDateQuery, serverNow, type DayString } from "@misty-ui/desktop";

/** The search over the calendar's sidebar. Enter on a date goes to it. */
export function CalendarSearchBox({
  searchBox,
  query,
  onQuery,
  onJump,
}: {
  searchBox: RefObject<HTMLInputElement | null>;
  query: string;
  onQuery(query: string): void;
  onJump(day: DayString): void;
}) {
  return (
    <SearchField
      ref={searchBox}
      wide
      aria-label="Search the calendar"
      placeholder="Search or jump to date"
      containerClassName="flex-1"
      value={query}
      onChange={(event) => onQuery(event.target.value)}
      onClear={() => onQuery("")}
      onKeyDown={(event) => {
        if (event.key !== "Enter") return;
        const jumped = parseDateQuery(query, { now: new Date(serverNow()) });
        if (!jumped) return;
        event.preventDefault();
        onJump(jumped);
        onQuery("");
      }}
    />
  );
}
