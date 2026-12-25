import { SquarePlus, Trash2, Ungroup, X } from "lucide-react";
import { useRef } from "react";
import {
  Button,
  Input,
  Popover,
  PopoverAnchor,
  PopoverContent,
  Separator,
  TabGroupSwatches,
} from "@misty/ui";
import { newTab } from "./browser_actions";
import { closeGroup, ungroup, updateGroup, useBrowserTabs } from "./browser_tabs";

/** Names, colors, and closes a tab group, beneath its label. Changes show as they are made. */
export function GroupEditor({ id, onClose }: { id: string; onClose(): void }) {
  const group = useBrowserTabs((state) => state.groups.find((item) => item.id === id));
  const anchor = useRef({
    getBoundingClientRect: () =>
      document.querySelector(`[data-browser-group="${CSS.escape(id)}"]`)?.getBoundingClientRect() ??
      new DOMRect(8, 38, 0, 0),
  });
  if (!group) return null;
  const act = (run: () => void) => () => {
    onClose();
    run();
  };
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
          <div className="-mx-1.5 -mb-1.5 flex flex-col">
            <Separator strong className="mb-1.5 h-(--hairline)" />
            <Button
              variant="quiet"
              justify="start"
              fill
              icon={SquarePlus}
              onClick={act(() => newTab(id))}
            >
              New tab in group
            </Button>
            <Button
              variant="quiet"
              justify="start"
              fill
              icon={Ungroup}
              onClick={act(() => ungroup(id))}
            >
              Ungroup
            </Button>
            <Button
              variant="quiet"
              justify="start"
              fill
              icon={X}
              onClick={act(() => closeGroup(id, true))}
            >
              Close group
            </Button>
            <Button
              variant="quiet"
              justify="start"
              fill
              icon={Trash2}
              onClick={act(() => closeGroup(id, false))}
            >
              Delete group
            </Button>
          </div>
        </form>
      </PopoverContent>
    </Popover>
  );
}
