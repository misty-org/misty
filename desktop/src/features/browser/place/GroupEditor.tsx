import { useRef } from "react";
import { Input, Popover, PopoverAnchor, PopoverContent, TabGroupSwatches } from "@misty-ui/desktop";
import { updateGroup, useBrowserTabs } from "./browserTabs";

/** Names and colors a tab group, beneath its chip or its label in the sidebar. Changes show as they are made. */
export function GroupEditor({ id, onClose }: { id: string; onClose(): void }) {
  const group = useBrowserTabs((state) => state.groups.find((item) => item.id === id));
  const anchor = useRef({
    getBoundingClientRect: () =>
      document
        .querySelector(
          `[data-reorder-item="${CSS.escape(`tab-group:${id}`)}"], [data-browser-group="${CSS.escape(id)}"]`,
        )
        ?.getBoundingClientRect() ?? new DOMRect(8, 38, 0, 0),
  });
  if (!group) return null;
  return (
    <Popover open onOpenChange={(open) => !open && onClose()}>
      <PopoverAnchor virtualRef={anchor} />
      <PopoverContent align="start" side="bottom" size="sm" aria-label="Edit tab group">
        <form
          className="flex flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            onClose();
          }}
        >
          <Input
            autoFocus
            aria-label="Group name"
            placeholder="Name this group"
            maxLength={80}
            value={group.title}
            onChange={(event) => updateGroup(id, { title: event.target.value })}
          />
          <TabGroupSwatches value={group.color} onChange={(color) => updateGroup(id, { color })} />
        </form>
      </PopoverContent>
    </Popover>
  );
}
