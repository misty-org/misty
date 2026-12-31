import type { ReactNode } from "react";
import {
  Download,
  FolderSync,
  FolderTree,
  Library,
  Lock,
  PencilLine,
  Plus,
  Star,
  StarOff,
  Tag,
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
  Text,
} from "@misty-ui/desktop";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { DOC_TYPE_LIST, docTypeMeta } from "@/features/spaces/artifacts/docTypes";
import { roomOf } from "@/features/spaces/rooms/roomKinds";
import { useLibrary } from "./LibraryProvider";
import { newKinds, type NewPlace } from "./libraryNew";
import { isShared, kindOf, titleOf } from "./libraryShelf";

export const ItemIcon = ({ item }: { item: Artifact }) => {
  const typed = docTypeMeta(item.doc_type);
  if (typed && !item.icon) {
    const Icon = typed.icon;
    return (
      <Text bare tone="muted" className="flex shrink-0">
        <Icon className="size-(--ui-icon)" />
      </Text>
    );
  }
  return <LibraryItemIcon kind={kindOf(item)} icon={item.icon} />;
};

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
      <MenuSubmenu icon={Tag} label="Typed document">
        {DOC_TYPE_LIST.map((entry) => (
          <MenuItem
            key={entry.type}
            icon={entry.icon}
            label={entry.label}
            onSelect={() => start("page", { ...place, docType: entry.type })}
          />
        ))}
      </MenuSubmenu>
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
  const parent = shelf.parentOf(item);
  const targets = shelf.items
    .filter(
      (other) =>
        other.id !== item.id &&
        other.id !== parent?.id &&
        !other.page_id &&
        !shelf.isDescendant(other.id, item.id),
    )
    .slice(0, 40);
  if (!targets.length && !parent) return null;
  return (
    <MenuSubmenu icon={FolderTree} label="Move / nest under">
      {targets.map((other) => (
        <MenuItem
          key={other.id}
          icon={<ItemIcon item={other} />}
          label={titleOf(other)}
          onSelect={() =>
            other.notebook && !item.notebook
              ? change(item, { notebookId: other.id, parentArtifactId: null })
              : change(item, { parentArtifactId: other.id, notebookId: null })
          }
        />
      ))}
      {parent ? (
        <>
          {targets.length ? <MenuSeparator /> : null}
          <MenuItem
            icon={Library}
            label="Top level"
            onSelect={() =>
              change(item, {
                notebookId: null,
                parentArtifactId: null,
                shared: isShared(item),
              })
            }
          />
        </>
      ) : null}
    </MenuSubmenu>
  );
}

/** Everything one can do with a notebook or a page, wherever it is listed. */
export function ItemMenu({ item, more }: { item: Artifact; more?: ReactNode }) {
  const {
    shelf,
    favorites,
    canWrite,
    manages,
    star,
    rename,
    setDocType,
    discard,
    download,
    upload,
    openDiskMirror,
  } = useLibrary();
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
        <>
          <MenuItem icon={PencilLine} label="Rename" onSelect={() => rename(item)} />
          <MenuSubmenu icon={Plus} label="New nested document">
            <NewPages place={{ parentArtifactId: item.id }} />
          </MenuSubmenu>
          <MenuSubmenu icon={Tag} label="Document type">
            <MenuCheckItem
              label="Plain document"
              checked={!item.doc_type}
              closeOnSelect
              onCheckedChange={() => setDocType(item, "")}
            />
            <MenuSeparator />
            {DOC_TYPE_LIST.map((entry) => (
              <MenuCheckItem
                key={entry.type}
                icon={entry.icon}
                label={entry.label}
                checked={item.doc_type === entry.type}
                closeOnSelect
                onCheckedChange={() => setDocType(item, entry.type)}
              />
            ))}
          </MenuSubmenu>
        </>
      ) : null}
      {item.created_by === shelf.me ? (
        <MenuSubmenu icon={isShared(item) ? UsersRound : Lock} label="Who can see it" width="lg">
          <AccessRows item={item} />
        </MenuSubmenu>
      ) : null}
      {canWrite ? <MoveTo item={item} /> : null}
      <MenuItem
        icon={FolderSync}
        label="Mirror to workspace folder"
        onSelect={() => openDiskMirror([item.id])}
      />
      {page ? null : (
        <>
          <MenuSeparator />
          <MenuItem icon={Download} label="Download" onSelect={() => download(item)} />
          {canWrite ? (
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
