import { ArrowUpDown, Check, Ellipsis, GripVertical } from "lucide-react";
import type { spaceIcons } from "@misty/ui";
import { useId, useRef, useState, type KeyboardEvent } from "react";
import {
  Checkbox,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  DragHandleButton,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  MenuItem,
  OverflowFadeText,
  Popover,
  PopoverAnchor,
  PopoverContent,
  reorderIds,
  Surface,
  Text,
  usePointerReorder,
} from "@misty/ui";
import { SidebarRow } from "./SidebarRow";
import { useSidebarPins, type SidebarPlaceId } from "./sidebar_pins_store";

export interface SidebarPlace {
  label: string;
  command?: string;
  tour?: string;
  icon: (typeof spaceIcons)[keyof typeof spaceIcons];
  current: boolean;
  disabled?: boolean;
  hidden?: boolean;
  open(): void;
}

type Places = Record<SidebarPlaceId, SidebarPlace>;

export function SidebarPinnedPlaces({ places }: { places: Places }) {
  const order = useSidebarPins((state) => state.order);
  const pinned = useSidebarPins((state) => state.pinned);
  return (
    <>
      {order
        .filter((id) => pinned.includes(id) && !places[id].hidden)
        .map((id) => {
          const { label, icon: Icon, current, open, command, tour, disabled } = places[id];
          return (
            <SidebarRow
              key={id}
              label={label}
              command={command}
              icon={<Icon aria-hidden="true" />}
              current={current}
              disabled={disabled}
              onOpen={open}
              data-tour={tour ?? `sidebar-${id}`}
            />
          );
        })}
    </>
  );
}

export function SidebarMore({ places }: { places: Places }) {
  const order = useSidebarPins((state) => state.order);
  const pinned = useSidebarPins((state) => state.pinned);
  const [reordering, setReordering] = useState(false);
  const opening = useRef(false);
  const rest = order.filter((id) => !pinned.includes(id) && !places[id].hidden);
  const startReordering = () => {
    opening.current = true;
  };
  const afterMenu = (event: Event) => {
    if (!opening.current) return;
    event.preventDefault();
    opening.current = false;
    setReordering(true);
  };

  return (
    <Popover open={reordering} onOpenChange={setReordering}>
      <DropdownMenu>
        <ContextMenu>
          <PopoverAnchor asChild>
            <ContextMenuTrigger asChild>
              <DropdownMenuTrigger asChild>
                <SidebarRow
                  data-tour="sidebar-more"
                  label="More"
                  icon={<Ellipsis aria-hidden="true" />}
                  current={rest.some((id) => places[id].current)}
                />
              </DropdownMenuTrigger>
            </ContextMenuTrigger>
          </PopoverAnchor>
          <ContextMenuContent onCloseAutoFocus={afterMenu}>
            <MenuItem icon={ArrowUpDown} label="Reorder pins" onSelect={startReordering} />
          </ContextMenuContent>
        </ContextMenu>
        <DropdownMenuContent side="right" align="start" onCloseAutoFocus={afterMenu}>
          {rest.map((id) => {
            const { label, icon: Icon, current, disabled, open } = places[id];
            return (
              <MenuItem
                key={id}
                icon={<Icon aria-hidden="true" />}
                label={label}
                disabled={disabled}
                shortcut={current ? <Check aria-hidden="true" /> : undefined}
                onSelect={open}
              />
            );
          })}
          {rest.length ? <DropdownMenuSeparator /> : null}
          <MenuItem icon={ArrowUpDown} label="Reorder pins" onSelect={startReordering} />
        </DropdownMenuContent>
      </DropdownMenu>
      <PopoverContent side="right" align="start" size="sm" kind="list">
        <ReorderPins places={places} />
      </PopoverContent>
    </Popover>
  );
}

function ReorderPins({ places }: { places: Places }) {
  const saved = useSidebarPins();
  const save = (order: SidebarPlaceId[], pinned = saved.pinned) => saved.set({ order, pinned });
  const toggle = (id: SidebarPlaceId, on: boolean) =>
    save(saved.order, on ? [...saved.pinned, id] : saved.pinned.filter((other) => other !== id));
  const moveBy = (id: SidebarPlaceId, direction: -1 | 1) => {
    const target = saved.order[saved.order.indexOf(id) + direction];
    if (target) save(reorderIds(saved.order, [id], target, direction === 1) as SidebarPlaceId[]);
  };
  const reorder = usePointerReorder({
    scope: useId(),
    axis: "y",
    getDrag: (id) => ({ id, label: places[id as SidebarPlaceId]?.label ?? id }),
    onDrop: (drag, target, after) =>
      save(reorderIds(saved.order, [drag.id], target, after) as SidebarPlaceId[]),
    onKeyboardMove: (id, direction) => moveBy(id as SidebarPlaceId, direction),
  });
  const nudge = (id: SidebarPlaceId) => (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    moveBy(id, event.key === "ArrowUp" ? -1 : 1);
  };

  return (
    <div {...reorder} role="list" aria-label="Pins" className="grid gap-0.5">
      {saved.order.map((id) => {
        const { label, icon: Icon } = places[id];
        return (
          <Surface
            tone="none"
            radius="md"
            wash="control"
            key={id}
            role="listitem"
            data-reorder-item={id}
            data-reorder-handle=""
            data-reorder-preview=""
            className="flex h-8 cursor-grab items-center gap-2 pl-2 active:cursor-grabbing"
          >
            <label className="flex min-w-0 flex-1 items-center gap-2">
              <Checkbox
                data-reorder-ignore=""
                checked={saved.pinned.includes(id)}
                onCheckedChange={(on) => toggle(id, on === true)}
              />
              <Text bare tone="muted" className="inline-flex shrink-0">
                <Icon aria-hidden="true" />
              </Text>
              <Text size="control">
                <OverflowFadeText>{label}</OverflowFadeText>
              </Text>
            </label>
            <DragHandleButton
              label={`Move ${label}`}
              hint="Drag, or use the arrow keys"
              onKeyDown={nudge(id)}
            >
              <GripVertical aria-hidden="true" />
            </DragHandleButton>
          </Surface>
        );
      })}
    </div>
  );
}
