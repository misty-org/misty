import type { ReactNode, Ref } from "react";
import { PanelRight, X } from "lucide-react";
import { FramedBar, IconButton, SearchField } from "@misty/ui";

/** The bar over the details: the open item's own header, or the search while nothing is open. */
export function CalendarDetailsBar({
  open,
  searchBox,
  query,
  onQuery,
  onClose,
  onHide,
}: {
  open?: ReactNode;
  searchBox: Ref<HTMLInputElement>;
  query: string;
  onQuery(query: string): void;
  onClose(): void;
  onHide(): void;
}) {
  return (
    <FramedBar
      start={
        open ?? (
          <SearchField
            ref={searchBox}
            aria-label="Search the calendar"
            placeholder="Search tasks and events"
            containerClassName="flex-1"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            onClear={() => onQuery("")}
          />
        )
      }
    >
      {open ? (
        <IconButton label="Close" onClick={onClose}>
          <X />
        </IconButton>
      ) : null}
      <IconButton label="Hide details" onClick={onHide}>
        <PanelRight />
      </IconButton>
    </FramedBar>
  );
}
