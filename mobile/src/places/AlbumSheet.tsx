import { afterSheet, BottomSheet, Button, ConfirmSheet, Icon, OptionRow, TextField } from "@misty/ui-native";
import { Images, Plus } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { countText, titleFor } from "./file_words";
import { makeAlbum, nameAlbum, putInAlbum, useKept, type Album } from "./kept_items";
import type { PhoneFile } from "./source";

/** Puts pictures and videos in an album. They stay where they are. */
export function AlbumSheet({ open, onClose, placeId, files }: { open: boolean; onClose: () => void; placeId: string; files: readonly PhoneFile[] }) {
  const albums = useKept((state) => state.albums);
  const [naming, setNaming] = useState(false);
  const put = (id: string) => {
    putInAlbum(id, placeId, files);
    onClose();
  };
  return (
    <>
      <BottomSheet open={open && !naming} onClose={onClose} title={`Add ${titleFor(files)} to an album`} footer={<Button size="lg" variant="secondary" label="Cancel" onPress={onClose} className="mx-3 mt-2" />}>
        <View className="gap-0.5">
          {albums.map(({ id, name, items }) => (
            <OptionRow key={id} label={name} detail={countText(items.length)} mark={<Icon icon={Images} color="cream-muted" />} onPress={() => put(id)} />
          ))}
          <OptionRow label="New album" mark={<Icon icon={Plus} color="cream-muted" />} onPress={() => setNaming(true)} />
        </View>
      </BottomSheet>
      <AlbumNameSheet
        open={open && naming}
        onClose={() => {
          onClose();
          afterSheet(() => setNaming(false));
        }}
        onNamed={(id) => putInAlbum(id, placeId, files)}
      />
    </>
  );
}

/** Makes an album, or gives one another name. */
export function AlbumNameSheet({ open, onClose, album, onNamed }: { open: boolean; onClose: () => void; album?: Album; onNamed?: (id: string) => void }) {
  const [name, setName] = useState(album?.name ?? "");
  const wanted = name.trim();
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title={album ? "Rename album" : "New album"}
      confirm={album ? "Rename" : "Create"}
      disabled={!wanted}
      onConfirm={() => {
        if (album) nameAlbum(album.id, wanted);
        else onNamed?.(makeAlbum(wanted));
        setName(album ? wanted : "");
      }}
    >
      {(submit) => <TextField autoFocus label="Name" value={name} onChangeText={setName} onSubmitEditing={submit} submitBehavior="submit" returnKeyType="done" />}
    </ConfirmSheet>
  );
}
