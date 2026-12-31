// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { Palette, Pencil, SquarePlus, Trash2, type LucideIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  notify,
  RenameItemDialog,
  RowActions,
  RowTools,
  useConfirmDelete,
  NavRow,
  OverflowFadeText,
  TagDot,
  Text,
  tagToneName,
} from "@misty-ui/desktop";
import { disk, type FinderTag } from "@/features/file-access";
import { messageOf } from "@/features/file-manager/format";
import { isMac } from "@/features/file-manager/keyLabels";
import { samePlace, type FilesPlace } from "@/features/file-manager/model";
import { goPress, type GoTo } from "@/features/file-manager/tabs/newTabPress";
import { refreshPlaces } from "./useFilesPlaces";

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
  onGo: GoTo;
}) {
  return (
    <NavRow
      current={here ?? (current !== null && samePlace(place, current))}
      {...goPress(place, onGo)}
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

/** A sidebar row with its actions in one ⋯ at its end, and the same ones on a right-click. */
export function RowWithMenu({
  label,
  menu,
  children,
}: {
  label: string;
  menu(): ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="group/row relative flex min-w-0">
      {children}
      <RowTools reveal="cover" ground="chrome">
        <RowActions label={label}>{menu}</RowActions>
      </RowTools>
    </div>
  );
}

export const NewTabItem = ({ place, onGo }: { place: FilesPlace; onGo: GoTo }) => (
  <MenuItem icon={SquarePlus} label="Open in new tab" onSelect={() => onGo(place, true)} />
);

const TAG_COLORS = [6, 7, 5, 2, 4, 3, 1, 0];

export function TagRow({
  tag,
  current,
  onGo,
}: {
  tag: FinderTag;
  current: FilesPlace | null;
  onGo: GoTo;
}) {
  const [renaming, setRenaming] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const place: FilesPlace = { kind: "tag", name: tag.name, color: tag.color };
  /** Some files may have changed even when it fails, so the tags are read again either way. */
  const change = (to: FinderTag | null) =>
    disk
      .changeTag(tag.name, to)
      .catch((cause: unknown) => {
        throw new Error(messageOf(cause, "The tag couldn't be changed."));
      })
      .finally(refreshPlaces);
  return (
    <>
      <RowWithMenu
        label={`Actions for ${tag.name}`}
        menu={() => (
          <>
            <NewTabItem place={place} onGo={onGo} />
            <MenuSeparator />
            <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(true)} />
            <MenuSubmenu icon={Palette} label="Color">
              <MenuRadioGroup
                aria-label="Color"
                value={String(tag.color)}
                onValueChange={(value) =>
                  void change({ name: tag.name, color: Number(value) }).catch((cause: unknown) =>
                    notify({
                      message: messageOf(cause, "The tag couldn't be changed."),
                      tone: "error",
                    }),
                  )
                }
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
                  what: isMac
                    ? "It comes off the files Spotlight finds in your home folder, and off files in your storage places. Files anywhere else keep it. No file is deleted."
                    : "It comes off the files in your storage places. No file is deleted.",
                  onConfirm: () => change(null),
                })
              }
            />
          </>
        )}
      >
        <PlaceRow
          place={place}
          current={current}
          mark={<TagDot color={tag.color} label={tagToneName(tag.color)} />}
          label={tag.name}
          onGo={onGo}
        />
      </RowWithMenu>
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
