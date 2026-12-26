import type { ReactNode } from "react";
import {
  Download,
  Library,
  Lock,
  PencilLine,
  Star,
  StarOff,
  Trash2,
  Upload,
  UsersRound,
} from "lucide-react";
import {
  LibraryItemIcon,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  useTouch,
} from "@misty/ui";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { roomOf } from "@/features/spaces/rooms/room_kinds";
import { useLibrary } from "./LibraryProvider";
import { newKinds, type NewPlace } from "./library_new";
import { isShared, kindOf, titleOf } from "./library_shelf";

export const ItemIcon = ({ item }: { item: Artifact }) => (
  <LibraryItemIcon kind={kindOf(item)} icon={item.icon} />
);

/** The kinds of page something new can be. */
export function NewPages({ place }: { place: NewPlace }) {
  const { start, upload, uploading } = useLibrary();
  return (
    <>
      {newKinds.map(([kind, label]) => (
        <MenuItem
          key={kind}
          icon={<LibraryItemIcon kind={kind} />}
          label={label}
          onSelect={() => start(kind, place)}
        />
      ))}
      <MenuSeparator />
      <MenuItem
        icon={Upload}
        label="Upload files"
        disabled={uploading}
        onSelect={() => upload(place)}
      />
    </>
  );
}

export function NewAnything({ shared }: { shared: boolean }) {
  const { start } = useLibrary();
  return (
    <>
      <MenuItem
        icon={<LibraryItemIcon kind="notebook" />}
        label="Notebook"
        onSelect={() => start("notebook", { shared })}
      />
      <MenuSeparator />
      <NewPages place={{ shared }} />
    </>
  );
}

/** Who can see it: the same two choices everywhere. In a notebook, a page follows it or stays private. */
export function AccessRows({ item }: { item: Artifact }) {
  const { shelf, spaceName, nameOf, change } = useLibrary();
  const mine = item.created_by === shelf.me;
  const book = item.notebook ? undefined : shelf.bookOf(item);
  const reason = mine ? undefined : `Only ${nameOf(item.created_by)} can change this`;
  const pick = (shared: boolean) => {
    if ((item.shared === true) !== shared) change(item, { shared });
  };
  return (
    <>
      <MenuCheckItem
        icon={book && !isShared(book) ? Lock : UsersRound}
        label={
          book
            ? `Same as ${titleOf(book)}: ${isShared(book) ? "shared" : "private"}`
            : `Shared: everyone in ${spaceName}`
        }
        checked={item.shared === true}
        disabled={!mine}
        reason={reason}
        closeOnSelect
        onCheckedChange={() => pick(true)}
      />
      <MenuCheckItem
        icon={Lock}
        label="Private: only you"
        checked={item.shared !== true}
        disabled={!mine}
        reason={reason}
        closeOnSelect
        onCheckedChange={() => pick(false)}
      />
    </>
  );
}

function MoveTo({ item }: { item: Artifact }) {
  const { shelf, change } = useLibrary();
  const book = shelf.bookOf(item);
  const books = shelf.top.filter((other) => other.notebook && other.id !== book?.id);
  if (!books.length && !book) return null;
  return (
    <MenuSubmenu icon={<LibraryItemIcon kind="notebook" />} label="Move to">
      {books.map((other) => (
        <MenuItem
          key={other.id}
          icon={<ItemIcon item={other} />}
          label={titleOf(other)}
          onSelect={() => change(item, { notebookId: other.id })}
        />
      ))}
      {book ? (
        <>
          {books.length ? <MenuSeparator /> : null}
          <MenuItem
            icon={Library}
            label="No notebook"
            onSelect={() => change(item, { notebookId: null, shared: isShared(item) })}
          />
        </>
      ) : null}
    </MenuSubmenu>
  );
}

/** Everything one can do with a notebook or a page, wherever it is listed. */
export function ItemMenu({ item, more }: { item: Artifact; more?: ReactNode }) {
  const { shelf, favorites, canWrite, manages, star, rename, discard, download, upload } =
    useLibrary();
  const touch = useTouch();
  const starred = favorites.includes(item.id);
  const page = roomOf(item) === "page";
  return (
    <>
      <MenuItem
        icon={starred ? StarOff : Star}
        label={starred ? "Remove from favorites" : "Add to favorites"}
        onSelect={() => star(item)}
      />
      {canWrite ? (
        <MenuItem icon={PencilLine} label="Rename" onSelect={() => rename(item)} />
      ) : null}
      {item.created_by === shelf.me ? (
        <MenuSubmenu icon={isShared(item) ? UsersRound : Lock} label="Who can see it" width="lg">
          <AccessRows item={item} />
        </MenuSubmenu>
      ) : null}
      {item.notebook || !canWrite ? null : <MoveTo item={item} />}
      {page ? null : (
        <>
          <MenuSeparator />
          <MenuItem icon={Download} label="Download" onSelect={() => download(item)} />
          {canWrite && !touch ? (
            <MenuItem
              icon={Upload}
              label="Upload new version"
              onSelect={() => upload(undefined, item)}
            />
          ) : null}
        </>
      )}
      {more}
      {canWrite && manages(item) ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Trash2} label="Move to Trash" danger onSelect={() => discard(item)} />
        </>
      ) : null}
    </>
  );
}
