import {
  AppWindow,
  Archive,
  AudioLines,
  ChartPie,
  ClipboardCopy,
  Copy,
  CopyPlus,
  Diff,
  Eraser,
  Eye,
  FileArchive,
  Files,
  FolderSearch,
  FolderTree,
  Handshake,
  Info,
  Link,
  ListTree,
  Merge,
  PackageOpen,
  Pencil,
  ImageMinus,
  Images,
  Plus,
  Scissors,
  Send,
  Share,
  SlidersHorizontal,
  SquareArrowOutUpRight,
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
  notify,
  TagDot,
  tagToneName,
} from "@misty/ui";
import { sourcesApi, type FinderTag } from "@/features/files";
import { desktopOs } from "@/shared/platform/desktop_os";
import type { FileActions } from "./file_actions";
import { useFilesChoices } from "./files_choices";
import { isArchive } from "./format";
import { isMac, keys } from "./key_labels";
import { albumRef, localPath, type FileItem } from "./model";
import { DiskOpenWithItems } from "./OpenWithItems";
import { targetsOf, usePane } from "./pane_context";
import { sourceOf } from "./sources";
import { usePlacesStore } from "./use_files_places";

export interface MenuContext {
  granted: boolean;
  macos: boolean;
  actions: FileActions;
  starred: ReadonlySet<string>;
  tags: FinderTag[];
  computers: { device: string; name: string }[];
  albums: { id: string; name: string }[];
  inAlbum?: string;
  quickLook(item: FileItem): void;
  info(item: FileItem): void;
}

const NO_COMPUTERS: { device: string; name: string; online: boolean }[] = [];

const SPEAKS = /\.(mp4|m4v|mov|mp3|m4a|aac|flac|ogg|oga|opus|wav|aif|aiff)$/i;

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

export function ItemMenu({ items, ctx }: { items: FileItem[]; ctx: MenuContext }) {
  if (!items.length) return null;
  const item = items[0];
  const refs = items.flatMap((each) => (each.folder ? [] : (albumRef(each) ?? [])));
  const one = items.length === 1;
  const source = item.source;
  if (sourceOf(item).inTrash) return <TrashRows items={items} ctx={ctx} />;
  const { actions } = ctx;
  const onDisk = items.every((each) => each.source.kind === "disk") && ctx.granted;
  const inPlaces = items.length > 0 && items.every((each) => each.source.kind === "source");
  const local = items.every((each) => localPath(each) !== undefined);
  const path = localPath(item);
  const allStarred = onDisk && items.every((each) => ctx.starred.has(each.id));
  const folders = items.filter((each) => each.folder);
  const os = desktopOs();
  const reveal =
    os === "macos" ? "Reveal in Finder" : os === "windows" ? "Show in Explorer" : "Show in folder";
  const opensOutside = !item.folder && onDisk;

  return (
    <>
      <MenuItem
        icon={SquareArrowOutUpRight}
        label="Open"
        shortcut={keys.open}
        onSelect={() => actions.open(item)}
      />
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
      {local ? (
        <>
          <MenuSeparator />
          {one ? (
            <MenuItem
              icon={Pencil}
              label="Rename"
              shortcut={keys.rename}
              onSelect={() => actions.rename(item)}
            />
          ) : onDisk ? (
            <MenuItem
              icon={Pencil}
              label={`Rename ${items.length} items`}
              onSelect={() => actions.batchRename(items)}
            />
          ) : null}
          <MenuItem
            icon={CopyPlus}
            label="Duplicate"
            shortcut={keys.duplicate}
            onSelect={() => actions.duplicate(items)}
          />
          {onDisk ? (
            one && isArchive(item.name) ? (
              <MenuItem icon={PackageOpen} label="Expand" onSelect={() => actions.extract(item)} />
            ) : (
              <MenuItem
                icon={FileArchive}
                label="Compress"
                onSelect={() => actions.compress(items)}
              />
            )
          ) : null}
          {onDisk && one ? (
            <MenuItem icon={Link} label="Make alias" onSelect={() => actions.makeAlias(item)} />
          ) : null}
          {one && item.folder && (item.source.kind === "disk" || item.source.kind === "source") ? (
            <MenuItem
              icon={Archive}
              label="Export as archive"
              onSelect={() => actions.exportArchive(item)}
            />
          ) : null}
          {onDisk && one && item.folder ? (
            <MenuItem icon={Handshake} label="Lend to agent" onSelect={() => actions.lend(item)} />
          ) : null}
        </>
      ) : null}
      {one && item.folder && source.kind === "source" ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Handshake} label="Lend to agent" onSelect={() => actions.lend(item)} />
        </>
      ) : null}
      {inPlaces ? (
        <>
          <MenuSeparator />
          <MenuSubmenu icon={Tag} label="Tags">
            <TagRows items={items} ctx={ctx} />
          </MenuSubmenu>
          {one && item.source.kind === "source" && SPEAKS.test(item.name) ? (
            <MenuItem
              icon={AudioLines}
              label="Transcribe"
              onSelect={() => {
                if (item.source.kind !== "source") return;
                void sourcesApi
                  .transcribe(item.source.source, item.source.stat.path)
                  .catch((cause: unknown) =>
                    notify({
                      message:
                        cause instanceof Error ? cause.message : "It couldn't be transcribed.",
                      tone: "error",
                    }),
                  );
              }}
            />
          ) : null}
        </>
      ) : null}
      {onDisk ? (
        <>
          <MenuSeparator />
          {ctx.macos && ctx.tags.length ? (
            <MenuSubmenu icon={Tag} label="Tags">
              <TagRows items={items} ctx={ctx} />
            </MenuSubmenu>
          ) : null}
          <MenuItem
            icon={allStarred ? StarOff : Star}
            label={allStarred ? "Unstar" : "Star"}
            onSelect={() => actions.star(items, !allStarred)}
          />
        </>
      ) : null}
      <MenuSeparator />
      {local ? (
        <MenuItem
          icon={Copy}
          label="Copy"
          shortcut={keys.copy}
          onSelect={() => actions.clip(items, false)}
        />
      ) : null}
      {local && ctx.granted ? (
        <MenuItem
          icon={Scissors}
          label="Cut"
          shortcut={keys.cut}
          onSelect={() => actions.clip(items, true)}
        />
      ) : null}
      <MenuItem
        icon={ClipboardCopy}
        label="Copy path"
        shortcut={keys.copyPath}
        onSelect={() => actions.copyPath(items)}
      />
      {one ? (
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
      {onDisk && ctx.computers.length ? (
        <MenuSubmenu icon={Send} label="Send to">
          {ctx.computers.map((computer) => (
            <MenuItem
              key={computer.device}
              label={computer.name}
              onSelect={() => actions.sendTo(items, computer)}
            />
          ))}
        </MenuSubmenu>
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
      <MenuSeparator />
      <MenuItem
        icon={Trash2}
        label="Move to Trash"
        shortcut={keys.trash}
        onSelect={() => void actions.trash(items)}
      />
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
  const computers = usePlacesStore((store) => store.sourcePlaces?.computers ?? NO_COMPUTERS);
  const albums = useAlbums((state) => state.albums);
  const place = pane.store.getState().place;
  useEffect(() => {
    if (useAlbums.getState().albums === null) useAlbums.getState().load();
  }, []);
  const { setInfo } = useFilesChoices();
  const ctx: MenuContext = {
    computers: computers.filter((computer) => computer.online),
    albums: albums ?? [],
    inAlbum: place.kind === "album" ? place.id : undefined,
    granted: pane.granted,
    macos: isMac,
    actions: pane.actions,
    starred,
    tags,
    quickLook: (target) => pane.store.getState().setQuick(target),
    info: (target) => {
      pane.store.getState().select([target.id]);
      setInfo(true);
    },
  };
  return <ItemMenu items={items} ctx={ctx} />;
}
