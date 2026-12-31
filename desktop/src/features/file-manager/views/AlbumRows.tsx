import { useEffect, useRef, useState } from "react";
import { GalleryVerticalEnd, Images, Pencil, Trash2 } from "lucide-react";
import {
  MenuItem,
  MenuSeparator,
  NavList,
  RenameItemDialog,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { albumsAPI, type Album } from "@/features/file-access";
import type { FilesPlace } from "@/features/file-manager/model";
import type { GoTo } from "@/features/file-manager/tabs/newTabPress";
import { everyPhoto } from "./photos";
import { NewTabItem, PlaceRow, RowWithMenu } from "@/features/file-manager/sidebar/SidebarRows";
import { createAlbum, useAlbums } from "./useAlbums";
import { usePlacesStore } from "@/features/file-manager/sidebar/useFilesPlaces";

function AlbumRow({
  album,
  current,
  onGo,
}: {
  album: Album;
  current: FilesPlace | null;
  onGo: GoTo;
}) {
  const [renaming, setRenaming] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const place: FilesPlace = { kind: "album", id: album.id, name: album.name };
  return (
    <>
      <RowWithMenu
        label={`Actions for ${album.name}`}
        menu={() => (
          <>
            <NewTabItem place={place} onGo={onGo} />
            <MenuSeparator />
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
          </>
        )}
      >
        <PlaceRow
          place={place}
          current={current}
          icon={Images}
          label={album.name}
          end={album.count ? String(album.count) : undefined}
          onGo={onGo}
        />
      </RowWithMenu>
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

export function AlbumRows({ current, onGo }: { current: FilesPlace | null; onGo: GoTo }) {
  const albums = useAlbums((state) => state.albums);
  const naming = useAlbums((state) => state.naming);
  const placed = usePlacesStore((state) => Boolean(state.sourcePlaces?.sources.length));
  const madeAlbum = useRef<{ id: string; name: string } | null>(null);
  useEffect(() => {
    if (useAlbums.getState().albums === null) useAlbums.getState().load();
  }, []);
  return (
    <>
      <NavList>
        {placed ? (
          <PlaceRow
            place={everyPhoto}
            current={current}
            icon={GalleryVerticalEnd}
            label={everyPhoto.name}
            onGo={onGo}
          />
        ) : null}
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
            madeAlbum.current = { id, name: name.trim() };
          }}
          onClose={() => {
            useAlbums.getState().stopNaming();
            const made = madeAlbum.current;
            madeAlbum.current = null;
            if (made) onGo({ kind: "album", id: made.id, name: made.name });
          }}
        />
      ) : null}
    </>
  );
}
