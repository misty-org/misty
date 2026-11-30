// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { Palette, Pencil, Trash2, type LucideIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  notify,
  RenameItemDialog,
  useConfirmDelete,
  NavRow,
  OverflowFadeText,
  TagDot,
  Text,
  tagToneName,
} from "@misty/ui";
import { disk, type FinderTag } from "@/features/files";
import { samePlace, type FilesPlace } from "./model";
import { refreshPlaces } from "./use_files_places";

export function PlaceRow({
  place,
  current,
  here,
  icon: Icon,
  mark,
  label,
  end,
  onGo,
}: {
  place: FilesPlace;
  current: FilesPlace | null;
  here?: boolean;
  icon?: LucideIcon;
  mark?: ReactNode;
  label: string;
  end?: string;
  onGo(place: FilesPlace): void;
}) {
  return (
    <NavRow
      current={here ?? (current !== null && samePlace(place, current))}
      onClick={() => onGo(place)}
      data-collection-place={JSON.stringify(place)}
    >
      {Icon ? <Icon aria-hidden="true" /> : mark}
      <OverflowFadeText full className="min-w-0 flex-1">
        {label}
      </OverflowFadeText>
      {end ? (
        <Text size="meta" tone="muted">
          {end}
        </Text>
      ) : null}
    </NavRow>
  );
}

const TAG_COLORS = [6, 7, 5, 2, 4, 3, 1, 0];

export function TagRow({
  tag,
  current,
  onGo,
}: {
  tag: FinderTag;
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
}) {
  const [renaming, setRenaming] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const change = (to: FinderTag | null) =>
    disk.changeTag(tag.name, to).then(
      () => refreshPlaces(),
      (cause: unknown) =>
        notify({
          message: cause instanceof Error ? cause.message : "The tag couldn't be changed.",
          tone: "error",
        }),
    );
  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <div>
            <PlaceRow
              place={{ kind: "tag", name: tag.name, color: tag.color }}
              current={current}
              mark={<TagDot color={tag.color} label={tagToneName(tag.color)} />}
              label={tag.name}
              onGo={onGo}
            />
          </div>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(true)} />
          <MenuSubmenu icon={Palette} label="Color">
            <MenuRadioGroup
              aria-label="Color"
              value={String(tag.color)}
              onValueChange={(value) => void change({ name: tag.name, color: Number(value) })}
            >
              {TAG_COLORS.map((color) => (
                <MenuRadioItem
                  key={color}
                  value={String(color)}
                  icon={<TagDot color={color} label={tagToneName(color)} />}
                  label={tagToneName(color)}
                />
              ))}
            </MenuRadioGroup>
          </MenuSubmenu>
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label="Delete tag"
            danger
            onSelect={() =>
              void confirm({
                title: `Delete the tag “${tag.name}”?`,
                what: "It comes off every file that has it. The files themselves stay.",
                onConfirm: async () => {
                  await change(null);
                },
              })
            }
          />
        </ContextMenuContent>
      </ContextMenu>
      {renaming ? (
        <RenameItemDialog
          title="Rename tag"
          initialName={tag.name}
          onConfirm={(name) => change({ name: name.trim(), color: tag.color })}
          onClose={() => setRenaming(false)}
        />
      ) : null}
      {dialog}
    </>
  );
}
