import {
  CalendarPlus,
  Check,
  ClipboardPaste,
  Copy,
  Files,
  Keyboard,
  ListTodo,
  Palette,
  Scissors,
  SquareArrowOutUpRight,
  Trash2,
} from "lucide-react";
import { ContextMenuContent, MenuItem, MenuSeparator, MenuSubmenu } from "@misty-ui/desktop";
import type { CalendarEventRecord } from "@misty/core/calendar/calendarTypes";
import { colorOfKind, kindOf, type KindColors } from "./calendarKinds";
import type { CalendarPlace } from "./calendarPoint";
import type { CalendarTask } from "./calendarTasks";
import { ColorChoices } from "./ColorChoices";
import { hasCopied, type CalendarPicked } from "./useCalendarPicked";

/** What a right-click on the calendar was on. */
export type CalendarTarget = {
  /** The item's block, or "" on an empty place. */
  gridId: string;
  place: CalendarPlace | null;
};

function ItemRows({
  target,
  picked,
  colors,
  onOpen,
  onComplete,
}: {
  target: CalendarTarget;
  picked: CalendarPicked;
  colors: KindColors;
  onOpen(gridId: string): void;
  onComplete(item: CalendarEventRecord, completed: boolean, gridId: string): void;
}) {
  const items = picked.itemsOf(picked.ids.includes(target.gridId) ? picked.ids : [target.gridId]);
  const [first] = items;
  if (!first) return null;
  const several = items.length > 1;
  const { item } = first;
  const color = items.every((other) => other.item.color === item.color) ? item.color : -1;
  const kind = kindOf(item.kind, item.created_by_kind === "bot");
  return (
    <>
      {several ? null : (
        <>
          <MenuItem
            icon={SquareArrowOutUpRight}
            label="Open"
            onSelect={() => onOpen(target.gridId)}
          />
          {item.kind === "event" ? null : (
            <MenuItem
              icon={Check}
              label={item.done_at ? "Mark not complete" : "Mark complete"}
              onSelect={() => onComplete(item, !item.done_at, target.gridId)}
            />
          )}
        </>
      )}
      <MenuSubmenu icon={Palette} label="Color" width="sm">
        <ColorChoices
          color={color}
          ownColor={colorOfKind(kind, colors)}
          onPick={(tone) => picked.recolor(tone, items)}
        />
      </MenuSubmenu>
      <MenuSeparator />
      <MenuItem icon={Scissors} label="Cut" shortcut="⌘X" onSelect={() => picked.cut(items)} />
      <MenuItem icon={Copy} label="Copy" shortcut="⌘C" onSelect={() => picked.copy(items)} />
      <MenuItem
        icon={Files}
        label="Duplicate"
        shortcut="⌘D"
        onSelect={() => picked.duplicate(items)}
      />
      <MenuSeparator />
      <MenuItem
        icon={Trash2}
        label="Delete"
        shortcut="⌫"
        danger
        onSelect={() => picked.removeAll(items)}
      />
    </>
  );
}

/** The calendar's right-click menu: an item's own, a task's, or that of an empty place. */
export function CalendarMenu({
  target,
  task,
  onOpenTask,
  onNew,
  onShortcuts,
  ...items
}: Parameters<typeof ItemRows>[0] & {
  /** The task that was clicked, which is changed on its own page. */
  task?: CalendarTask;
  onOpenTask(taskId: string): void;
  onNew(place: CalendarPlace): void;
  onShortcuts(): void;
}) {
  const { place } = target;
  if (task)
    return (
      <ContextMenuContent>
        <MenuItem icon={ListTodo} label="Open task" onSelect={() => onOpenTask(task.id)} />
      </ContextMenuContent>
    );
  if (target.gridId)
    return (
      <ContextMenuContent>
        <ItemRows target={target} {...items} />
      </ContextMenuContent>
    );
  return (
    <ContextMenuContent>
      <MenuItem
        icon={CalendarPlus}
        label="New item"
        disabled={!place}
        onSelect={() => place && onNew(place)}
      />
      <MenuItem
        icon={ClipboardPaste}
        label="Paste"
        shortcut="⌘V"
        disabled={!place || !hasCopied()}
        onSelect={() => place && items.picked.paste(place)}
      />
      <MenuSeparator />
      <MenuItem icon={Keyboard} label="Keyboard shortcuts" shortcut="?" onSelect={onShortcuts} />
    </ContextMenuContent>
  );
}
