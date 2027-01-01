import {
  BottomSheet,
  Button,
  EmptyState,
  FileKindMark,
  OptionRow,
  SearchField,
} from "@misty-ui/mobile";
import { useState } from "react";
import { kindOf, sizeText, titleOf } from "@/features/library/kinds";
import { latest, useLibrary } from "@/state/libraryStore";

/** Picks files of the Space's Library for a message to point to. Private ones can't be sent to others. */
export function LibraryPickSheet({
  spaceId,
  open,
  picked,
  most,
  onClose,
  onPick,
}: {
  spaceId: string;
  open: boolean;
  picked: readonly string[];
  most: number;
  onClose: () => void;
  onPick: (ids: string[]) => void;
}) {
  const files = useLibrary((state) => state.files).filter(
    (file) => file.spaceId === spaceId && file.open,
  );
  const [query, setQuery] = useState("");
  const asked = query.trim().toLowerCase();
  const shown = files
    .filter((file) => file.name.toLowerCase().includes(asked))
    .sort((a, b) => latest(b).at - latest(a).at);
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Library files"
      footer={
        <Button size="lg" variant="primary" label="Done" onPress={onClose} className="mx-3 mt-2" />
      }
    >
      {files.length ? (
        <SearchField
          label="Search the library"
          value={query}
          onChangeText={setQuery}
          className="mx-3 mb-2"
        />
      ) : null}
      {shown.map((file) => {
        const has = picked.includes(file.id);
        return (
          <OptionRow
            key={file.id}
            many
            mark={<FileKindMark bare kind={kindOf(file.name)} emoji={file.icon} />}
            label={titleOf(file.name)}
            line={sizeText(latest(file).size)}
            selected={has}
            disabled={!has && picked.length >= most}
            onPress={() =>
              onPick(has ? picked.filter((id) => id !== file.id) : [...picked, file.id])
            }
          />
        );
      })}
      {shown.length ? null : (
        <EmptyState
          title={
            files.length
              ? `Nothing matches “${query.trim()}”`
              : "Nothing in this Space’s library is shared yet"
          }
        />
      )}
    </BottomSheet>
  );
}
