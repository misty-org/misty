import { useEffect, useState } from "react";
import { Images, Pencil, Trash2 } from "lucide-react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MenuItem,
  MenuSeparator,
  NavList,
  RenameItemDialog,
  useConfirmDelete,
} from "@misty/ui";
import { albumsAPI, type Album } from "@/features/files";
import type { FilesPlace } from "./model";
import { PlaceRow } from "./SidebarRows";
import { createAlbum, useAlbums } from "./use_albums";

function AlbumRow({
  album,
  current,
  onGo,
}: {
  album: Album;
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
}) {
  const [renaming, setRenaming] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <div>
            <PlaceRow
              place={{ kind: "album", id: album.id, name: album.name }}
              current={current}
              icon={Images}
              label={album.name}
              end={album.count ? String(album.count) : undefined}
              onGo={onGo}
            />
          </div>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <MenuItem icon={Pencil} label="Rename" onSelect={() => setRenaming(true)} />
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label="Delete album"
            danger
            onSelect={() =>
              void confirm({
                title: `Delete the album “${album.name}”?`,
                what: "Only the album goes. Its pictures and videos stay where they are.",
                onConfirm: () => albumsAPI.remove(album.id),
              })
            }
          />
        </ContextMenuContent>
      </ContextMenu>
      {renaming ? (
        <RenameItemDialog
          title="Rename album"
          initialName={album.name}
          onConfirm={(name) => albumsAPI.rename(album.id, name.trim())}
          onClose={() => setRenaming(false)}
        />
      ) : null}
      {dialog}
    </>
  );
}

export function AlbumRows({
  current,
  onGo,
}: {
  current: FilesPlace | null;
  onGo(place: FilesPlace): void;
}) {
  const albums = useAlbums((state) => state.albums);
  const naming = useAlbums((state) => state.naming);
  useEffect(() => {
    if (useAlbums.getState().albums === null) useAlbums.getState().load();
  }, []);
  return (
    <>
      <NavList>
        {(albums ?? []).map((album) => (
          <AlbumRow key={album.id} album={album} current={current} onGo={onGo} />
        ))}
      </NavList>
      {naming ? (
        <RenameItemDialog
          title="New album"
          initialName=""
          confirmLabel="Create"
          onConfirm={async (name) => {
            const id = await createAlbum(name, naming.adding);
            onGo({ kind: "album", id, name: name.trim() });
          }}
          onClose={() => useAlbums.getState().stopNaming()}
        />
      ) : null}
    </>
  );
}
