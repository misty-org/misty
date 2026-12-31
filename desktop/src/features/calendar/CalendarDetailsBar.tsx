import type { ReactNode, Ref } from "react";
import { PanelRight, X } from "lucide-react";
import { FramedBar, IconButton, SearchField, Text } from "@misty-ui/desktop";

/** The bar over the details: the open item's own header, a fallback search on touch/collapsed views, or a quiet label. */
export function CalendarDetailsBar({
  open,
  showSearch = false,
  searchBox,
  query,
  onQuery,
  onClose,
  onHide,
}: {
  open?: ReactNode;
  showSearch?: boolean;
  searchBox: Ref<HTMLInputElement>;
  query: string;
  onQuery(query: string): void;
  onClose(): void;
  onHide(): void;
}) {
  return (
    <FramedBar
      start={
        open ??
        (showSearch ? (
          <SearchField
            ref={searchBox}
            aria-label="Search the calendar"
            placeholder="Search or jump to date"
            containerClassName="flex-1"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
            onClear={() => onQuery("")}
          />
        ) : (
          <Text size="control" weight="medium" tone="muted" className="pl-1">
            Overview
          </Text>
        ))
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
