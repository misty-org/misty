import { BottomSheet, Button, EmptyState, FileKindMark, OptionRow, SearchField } from "@misty/ui-native";
import { useState } from "react";
import { kindOf, sizeText, titleOf } from "@/library/kinds";
import { latest, useLibrary } from "@/model/library_store";

/** Picks files of the Space's Library for a message to point to. */
export function LibraryPickSheet({ spaceId, open, picked, most, onClose, onPick }: { spaceId: string; open: boolean; picked: readonly string[]; most: number; onClose: () => void; onPick: (ids: string[]) => void }) {
  const files = useLibrary((state) => state.files).filter((file) => file.spaceId === spaceId);
  const [query, setQuery] = useState("");
  const asked = query.trim().toLowerCase();
  const shown = files.filter((file) => file.name.toLowerCase().includes(asked)).sort((a, b) => latest(b).at - latest(a).at);
  return (
    <BottomSheet full open={open} onClose={onClose} title="Library files" footer={<Button size="lg" variant="primary" label="Done" onPress={onClose} className="mx-3 mt-2" />}>
      {files.length ? <SearchField label="Search the library" value={query} onChangeText={setQuery} className="mx-3 mb-2" /> : null}
      {shown.map((file) => {
        const has = picked.includes(file.id);
        return (
          <OptionRow
            key={file.id}
            many
            mark={<FileKindMark bare kind={kindOf(file.name)} />}
            label={titleOf(file.name)}
            line={sizeText(latest(file).size)}
            selected={has}
            disabled={!has && picked.length >= most}
            onPress={() => onPick(has ? picked.filter((id) => id !== file.id) : [...picked, file.id])}
          />
        );
      })}
      {shown.length ? null : <EmptyState title={files.length ? `Nothing matches “${query.trim()}”` : "This Space’s library is empty"} />}
    </BottomSheet>
  );
}
