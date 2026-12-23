import {
  AppWindow,
  Archive,
  ArrowRightLeft,
  ChartPie,
  ClipboardCopy,
  Copy,
  Columns2,
  CopyPlus,
  Diff,
  Eraser,
  Eye,
  FileArchive,
  Files,
  FolderInput,
  FolderPlus,
  FolderSearch,
  FolderTree,
  Info,
  Link,
  ListTree,
  Merge,
  PackageOpen,
  Pencil,
  Pin as PinIcon,
  PinOff,
  ImageMinus,
  Images,
  Plus,
  Scissors,
  Share,
  SlidersHorizontal,
  SquareArrowOutUpRight,
  SquarePlus,
  Star,
  StarOff,
  Tag,
  Trash2,
  Undo2,
} from "lucide-react";
import { platform } from "@/shared/platform/os";
import { FINDER_COLORS } from "./finder_colors";
import { useAlbums } from "./use_albums";
import { useEffect, useState } from "react";
import {
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  TagDot,
  tagToneName,
} from "@misty/ui";
import { type FinderTag } from "@/features/files";
import { desktopOs } from "@/shared/platform/desktop_os";
import type { FileActions } from "./file_actions";
import { useFilesChoices } from "./files_choices";
import { countText, isArchive, isPictured } from "./format";
import { isMac, keys } from "./key_labels";
import { albumRef, localPath, placeInside, spotOf, type FileItem } from "./model";
import { DiskOpenWithItems } from "./OpenWithItems";
import { otherPaneTakes, sendToOther } from "./other_pane";
import { targetsOf, usePane } from "./pane_context";
import { askUnpin, pinFolders, pinnable, pinOf, type Pin } from "./pins";
import { sourceOf } from "./sources";
import { useTabs, useTabsStore } from "./store/tabs_store";
import { useItemTrashWords } from "./trash_words";
import { usePlacesStore } from "./use_files_places";

export interface MenuContext {
  macos: boolean;
  actions: FileActions;
  starred: ReadonlySet<string>;
  tags: FinderTag[];
  albums: { id: string; name: string }[];
  inAlbum?: string;
  quickLook(item: FileItem): void;
  info(item: FileItem): void;
  /** Opens folders in tabs of their own; left out where none of the items opens. */
  openInTabs?(): void;
  /** Sends the items to the other pane, while two are open; a way it can't go is left out. */
  otherPane?: { copy?(): void; move?(): void };
  /** Pins folders to the sidebar, or unpins the one that is; left out for anything else. */
  pin?: { folders: string[] } | { pinned: Pin };
}

function TagRows({ items, ctx }: { items: FileItem[]; ctx: MenuContext }) {
  const choices = ctx.tags.length ? ctx.tags : FINDER_COLORS;
  return (
    <>
      {choices.map((tag) => {
        const on = items.every((item) => item.tags.some((other) => other.name === tag.name));
        return (
          <MenuCheckItem
            key={tag.name}
            icon={<TagDot color={tag.color} label={tagToneName(tag.color)} />}
            label={tag.name}
            checked={on}
            onCheckedChange={() => ctx.actions.tag(items, tag, !on)}
          />
        );
      })}
      <MenuSeparator />
      <MenuItem icon={Plus} label="New tag" onSelect={() => ctx.actions.newTag(items)} />
    </>
  );
}

function TrashRows({ items, ctx }: { items: FileItem[]; ctx: MenuContext }) {
  const deletable = sourceOf(items[0]).purge !== undefined;
  return (
    <>
      <MenuItem icon={Undo2} label="Put back" onSelect={() => ctx.actions.putBack(items)} />
      {ctx.macos ? (
        <MenuItem
          icon={FolderInput}
          label="Move to a folder"
          onSelect={() => void ctx.actions.moveFromTrash(items)}
        />
      ) : null}
      {deletable ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={Eraser}
            label="Delete immediately"
            danger
            onSelect={() => ctx.actions.deleteFromTrash(items)}
          />
        </>
      ) : null}
    </>
  );
}

function PinItem({ pin }: { pin: MenuContext["pin"] }) {
  if (!pin) return null;
  return "pinned" in pin ? (
    <MenuItem icon={PinOff} label="Unpin from sidebar" onSelect={() => askUnpin(pin.pinned)} />
  ) : (
    <MenuItem icon={PinIcon} label="Pin to sidebar" onSelect={() => void pinFolders(pin.folders)} />
  );
}

export function ItemMenu({ items, ctx }: { items: FileItem[]; ctx: MenuContext }) {
  const removal = useItemTrashWords(items);
  if (!items.length) return null;
  const item = items[0];
  const refs = items.flatMap((each) => (each.folder ? [] : (albumRef(each) ?? [])));
  const one = items.length === 1;
  if (sourceOf(item).inTrash) return <TrashRows items={items} ctx={ctx} />;
  const { actions } = ctx;
  const onDisk = items.every((each) => each.source.kind === "disk");
  const inPlaces = items.length > 0 && items.every((each) => each.source.kind === "source");
  /** On another computer, where nothing opens in an app and there are no tags, stars or albums. */
  const far = items.some((each) => each.source.kind === "computer");
  const carried = items.every(spotOf);
  const path = localPath(item);
  const allStarred = onDisk && items.every((each) => ctx.starred.has(each.id));
  const folders = items.filter((each) => each.folder);
  const os = desktopOs();
  const reveal =
    os === "macos" ? "Reveal in Finder" : os === "windows" ? "Show in Explorer" : "Show in folder";
  const opensOutside = !item.folder && onDisk;
  const files = items.filter((each) => !each.folder);
  const texts =
    files.length === 2 &&
    items.length === 2 &&
    files.every((each) => !isPictured(each.name) && !isArchive(each.name));
  const duplicate = (
    <MenuItem
      icon={CopyPlus}
      label="Duplicate"
      shortcut={keys.duplicate}
      onSelect={() => actions.duplicate(items)}
    />
  );

  return (
    <>
      {(one && (item.folder || !far)) || (files.length && !far) ? (
        <MenuItem
          icon={SquareArrowOutUpRight}
          label={one ? "Open" : `Open ${countText(files.length, "file")}`}
          shortcut={keys.open}
          onSelect={() => (one ? actions.open(item) : actions.openFiles(items))}
        />
      ) : null}
      {ctx.openInTabs ? (
        <MenuItem
          icon={SquarePlus}
          label={folders.length > 1 ? "Open in new tabs" : "Open in new tab"}
          onSelect={ctx.openInTabs}
        />
      ) : null}
      {one && opensOutside ? (
        <MenuSubmenu icon={AppWindow} label="Open with">
          {path ? (
            <DiskOpenWithItems path={path} onOpen={(app) => actions.openWith(item, app)} />
          ) : null}
        </MenuSubmenu>
      ) : null}
      {one && !item.folder ? (
        <MenuItem
          icon={Eye}
          label="Quick Look"
          shortcut={keys.quickLook}
          onSelect={() => ctx.quickLook(item)}
        />
      ) : null}
      {one ? (
        <MenuItem
          icon={Info}
          label="Get info"
          shortcut={keys.info}
          onSelect={() => ctx.info(item)}
        />
      ) : null}
      {onDisk ? (
        <>
          <MenuSeparator />
          {one ? (
            <MenuItem
              icon={Pencil}
              label="Rename"
              shortcut={keys.rename}
              onSelect={() => actions.rename(item)}
            />
          ) : (
            <MenuItem
              icon={Pencil}
              label={`Rename ${items.length} items`}
              onSelect={() => actions.batchRename(items)}
            />
          )}
          {duplicate}
          <MenuItem
            icon={FolderPlus}
            label={`New folder with ${countText(items.length)}`}
            onSelect={() => actions.folderWith(items)}
          />
          {texts ? (
            <MenuItem icon={Diff} label="Compare" onSelect={() => actions.compare(items)} />
          ) : null}
          {one && isArchive(item.name) ? (
            <MenuItem icon={PackageOpen} label="Expand" onSelect={() => actions.extract(item)} />
          ) : (
            <MenuItem
              icon={FileArchive}
              label="Compress"
              onSelect={() => actions.compress(items)}
            />
          )}
          {one ? (
            <MenuItem icon={Link} label="Make alias" onSelect={() => actions.makeAlias(item)} />
          ) : null}
          {one && item.folder ? (
            <MenuItem
              icon={Archive}
              label="Export as archive"
              onSelect={() => actions.exportArchive(item)}
            />
          ) : null}
        </>
      ) : null}
      {far && carried ? (
        <>
          <MenuSeparator />
          {one ? (
            <MenuItem
              icon={Pencil}
              label="Rename"
              shortcut={keys.rename}
              onSelect={() => actions.rename(item)}
            />
          ) : null}
          {duplicate}
        </>
      ) : null}
      {inPlaces ? (
        <>
          <MenuSeparator />
          {one && sourceOf(item).canRename ? (
            <MenuItem
              icon={Pencil}
              label="Rename"
              shortcut={keys.rename}
              onSelect={() => actions.rename(item)}
            />
          ) : null}
          {one && item.folder ? (
            <MenuItem
              icon={Archive}
              label="Export as archive"
              onSelect={() => actions.exportArchive(item)}
            />
          ) : null}
          {carried ? duplicate : null}
          <MenuSubmenu icon={Tag} label="Tags">
            <TagRows items={items} ctx={ctx} />
          </MenuSubmenu>
        </>
      ) : null}
      {onDisk ? (
        <>
          <MenuSeparator />
          {ctx.macos ? (
            <MenuSubmenu icon={Tag} label="Tags">
              <TagRows items={items} ctx={ctx} />
            </MenuSubmenu>
          ) : null}
          <MenuItem
            icon={allStarred ? StarOff : Star}
            label={allStarred ? "Unstar" : "Star"}
            onSelect={() => actions.star(items, !allStarred)}
          />
          <PinItem pin={ctx.pin} />
        </>
      ) : null}
      <MenuSeparator />
      {carried ? (
        <MenuItem
          icon={Copy}
          label="Copy"
          shortcut={keys.copy}
          onSelect={() => actions.clip(items, false)}
        />
      ) : null}
      {carried ? (
        <MenuItem
          icon={Scissors}
          label="Cut"
          shortcut={keys.cut}
          onSelect={() => actions.clip(items, true)}
        />
      ) : null}
      {ctx.otherPane ? (
        <>
          <MenuItem
            icon={Columns2}
            label="Copy to other pane"
            shortcut={keys.copyToOther}
            disabled={!ctx.otherPane.copy}
            onSelect={ctx.otherPane.copy}
          />
          <MenuItem
            icon={ArrowRightLeft}
            label="Move to other pane"
            shortcut={keys.moveToOther}
            disabled={!ctx.otherPane.move}
            onSelect={ctx.otherPane.move}
          />
        </>
      ) : null}
      <MenuItem
        icon={ClipboardCopy}
        label="Copy path"
        shortcut={keys.copyPath}
        onSelect={() => actions.copyPath(items)}
      />
      {one && onDisk ? (
        <MenuItem
          icon={FolderSearch}
          label={reveal}
          shortcut={keys.reveal}
          onSelect={() => actions.reveal(item)}
        />
      ) : null}
      {onDisk && (ctx.macos || platform() === "windows") ? (
        <MenuItem icon={Share} label="Share" onSelect={() => actions.share(items)} />
      ) : null}
      {refs.length ? (
        <MenuSubmenu icon={Images} label="Add to album">
          {ctx.albums.map((album) => (
            <MenuItem
              key={album.id}
              label={album.name}
              onSelect={() => useAlbums.getState().add(album.id, refs)}
            />
          ))}
          {ctx.albums.length ? <MenuSeparator /> : null}
          <MenuItem
            icon={Plus}
            label="New album"
            onSelect={() => useAlbums.getState().startNew(refs)}
          />
        </MenuSubmenu>
      ) : null}
      {ctx.inAlbum && refs.length ? (
        <MenuItem
          icon={ImageMinus}
          label="Remove from album"
          onSelect={() => useAlbums.getState().take(ctx.inAlbum as string, refs)}
        />
      ) : null}
      {onDisk && one ? (
        <MenuItem
          icon={SlidersHorizontal}
          label="Attributes"
          onSelect={() => actions.attributes(item)}
        />
      ) : null}
      {onDisk && (folders.length === 2 || (one && item.folder)) ? (
        <>
          <MenuSeparator />
          {folders.length === 2 && items.length === 2 ? (
            <MenuItem icon={Diff} label="Compare" onSelect={() => actions.compare(items)} />
          ) : null}
          {folders.length === 2 && items.length === 2 ? (
            <MenuItem icon={Merge} label="Merge" onSelect={() => actions.merge(items)} />
          ) : null}
          {one && path ? (
            <MenuItem
              icon={Files}
              label="Find duplicates"
              onSelect={() => actions.duplicates(path)}
            />
          ) : null}
          {one && path ? (
            <MenuItem icon={ChartPie} label="Show sizes" onSelect={() => actions.sizes(path)} />
          ) : null}
          {one && path ? (
            <MenuItem icon={FolderTree} label="Organize" onSelect={() => actions.organize(path)} />
          ) : null}
          {one && path ? (
            <MenuItem icon={ListTree} label="Flatten" onSelect={() => actions.flatten(path)} />
          ) : null}
        </>
      ) : null}
      {items.every((each) => sourceOf(each).canTrash) ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label={removal.label}
            shortcut={keys.trash}
            danger={removal.forGood}
            onSelect={() => void actions.trash(items)}
          />
        </>
      ) : null}
      {onDisk ? (
        <MenuItem
          icon={Eraser}
          label="Delete immediately"
          shortcut={keys.deleteNow}
          danger
          onSelect={() => actions.deleteNow(items)}
        />
      ) : null}
    </>
  );
}

export function ItemMenuFor({ item }: { item: FileItem }) {
  const pane = usePane();
  const [items] = useState(() => targetsOf(pane, item));
  const starred = usePlacesStore((store) => store.starred);
  const tags = usePlacesStore((store) => store.tags);
  const sourcePlaces = usePlacesStore((store) => store.sourcePlaces);
  const albums = useAlbums((state) => state.albums);
  const place = pane.store.getState().place;
  useEffect(() => {
    if (useAlbums.getState().albums === null) useAlbums.getState().load();
  }, []);
  const { setInfo } = useFilesChoices();
  const tabs = useTabsStore();
  const two = useTabs((state) => state.sides.length > 1);
  const inside = items.flatMap((each) => placeInside(each, place) ?? []);
  const send = (copy: boolean) =>
    otherPaneTakes(tabs, items, copy) ? () => sendToOther(tabs, items, copy) : undefined;
  const pinned = items.length === 1 ? pinOf(localPath(items[0]), sourcePlaces) : undefined;
  const pinning = pinnable(items, sourcePlaces);
  const ctx: MenuContext = {
    pin: pinned ? { pinned } : pinning.length ? { folders: pinning } : undefined,
    albums: albums ?? [],
    inAlbum: place.kind === "album" ? place.id : undefined,
    macos: isMac,
    actions: pane.actions,
    starred,
    tags,
    openInTabs: inside.length
      ? () => inside.forEach((folder) => tabs.getState().openTab(folder))
      : undefined,
    otherPane: two ? { copy: send(true), move: send(false) } : undefined,
    quickLook: (target) => pane.store.getState().setQuick(target),
    info: (target) => {
      pane.store.getState().select([target.id]);
      setInfo(true);
    },
  };
  return <ItemMenu items={items} ctx={ctx} />;
}
