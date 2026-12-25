import { useMemo, type ReactNode, type RefObject } from "react";
import { PanelRight, X } from "lucide-react";
import { FramedBar, IconButton, Popover, PopoverAnchor, PopoverContent } from "@misty/ui";

/** The open item beside its block, while the panel that would hold it is hidden. */
export function CalendarItemPopover(props: {
  itemId: string;
  root: RefObject<HTMLDivElement | null>;
  label: string;
  header: ReactNode;
  children: ReactNode;
  focus: boolean;
  onDock: () => void;
  onClose: () => void;
}) {
  const { itemId, root } = props;
  const anchor = useMemo(
    () => ({
      current: {
        getBoundingClientRect: () => {
          const block = root.current?.querySelector(`[data-calendar-item="${CSS.escape(itemId)}"]`);
          return (block ?? root.current ?? document.body).getBoundingClientRect();
        },
      },
    }),
    [itemId, root],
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
