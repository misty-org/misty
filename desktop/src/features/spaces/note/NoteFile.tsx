import { RotateCcw } from "lucide-react";
import { Button, LibraryFileBlock, OnlyYouMark, Text } from "@misty-ui/desktop";
import { artifactsAPI } from "@features/spaces/api/artifacts";
import { ItemIcon } from "@features/spaces/library/LibraryMenus";
import { useLibrary } from "@features/spaces/library/LibraryProvider";
import { isShared, titleOf } from "@features/spaces/library/libraryShelf";
import { prefetchLibraryArtifact } from "@features/spaces/library/libraryWarmup";
import { useFate } from "./noteMissing";
import { usePicture } from "./notePictures";

/** Something of the Library on a note: its name, and what a sheet, slides or a whiteboard hold. */
export function NoteFile({ id }: { id: string; editable: boolean }) {
  const { spaceId, shelf, loaded, manages, open, restore } = useLibrary();
  const item = shelf.find(id);
  const fate = useFate(spaceId, id, loaded && !item);
  const picture = usePicture(item);
  if (!item) {
    // Someone else's private note leaves no trace here.
    if (!fate?.trashed_at) return null;
    return (
      <div className="flex items-center gap-2">
        <Text tone="muted">{titleOf(fate)} is in Trash</Text>
        {manages(fate) ? (
          <Button variant="quiet" size="sm" icon={RotateCcw} onClick={() => restore(fate)}>
            Restore
          </Button>
        ) : null}
      </div>
    );
  }
  const book = shelf.bookOf(item);
  return (
    <LibraryFileBlock
      title={titleOf(item)}
      icon={<ItemIcon item={item} />}
      mark={book && isShared(book) && !isShared(item) ? <OnlyYouMark /> : undefined}
      picture={picture}
      onPrepare={() => prefetchLibraryArtifact(item)}
      onOpen={() => open(item)}
    />
  );
}

/** Puts a file inside a note: it is in no list, and exactly as private as the note. */
export function uploadInto(note: { space_id: string; id: string }, file: File) {
  return artifactsAPI.create(note.space_id, file.name, file, {
    mime: file.type || undefined,
    place: { page_id: note.id },
  });
}
