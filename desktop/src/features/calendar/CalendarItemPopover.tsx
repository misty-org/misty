import { useMemo, type ReactNode, type RefObject } from "react";
import { PanelRight, X } from "lucide-react";
import { FramedBar, IconButton, Popover, PopoverAnchor, PopoverContent } from "@misty-ui/desktop";

/** The open item beside its block, while the panel that would hold it is hidden. */
export function CalendarItemPopover(props: {
  itemId: string;
  /** When the item is. The panel follows its block to the new place when this changes. */
  place: string;
  root: RefObject<HTMLDivElement | null>;
  label: string;
  header: ReactNode;
  children: ReactNode;
  focus: boolean;
  onDock: () => void;
  onClose: () => void;
}) {
  const { itemId, place, root } = props;
  const anchor = useMemo(
    () => ({
      current: {
        getBoundingClientRect: () => {
          const block = root.current?.querySelector(`[data-calendar-item="${CSS.escape(itemId)}"]`);
          return (block ?? root.current ?? document.body).getBoundingClientRect();
        },
      },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new anchor for each new place
    [itemId, place, root],
  );
  return (
    <Popover open onOpenChange={(open) => !open && props.onClose()}>
      <PopoverAnchor virtualRef={anchor} />
      <PopoverContent
        kind="flush"
        size="lg"
        side="right"
        align="start"
        collisionPadding={8}
        aria-label={props.label}
        onInteractOutside={(event) => {
          // Dragging the open item's own block moves it and leaves this open.
          const block = `[data-calendar-item="${CSS.escape(itemId)}"], [data-calendar-edge]`;
          if (event.target instanceof Element && event.target.closest(block)) {
            event.preventDefault();
          }
        }}
        onOpenAutoFocus={(event) => {
          if (!props.focus) event.preventDefault();
        }}
      >
        <FramedBar size="tools" start={props.header}>
          <IconButton label="Open in the panel" onClick={props.onDock}>
            <PanelRight />
          </IconButton>
          <IconButton label="Close" onClick={props.onClose}>
            <X />
          </IconButton>
        </FramedBar>
        {props.children}
      </PopoverContent>
    </Popover>
  );
}
