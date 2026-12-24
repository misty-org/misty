import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import { ConfirmSheet, Field } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useMemory } from "@/model/memory_store";
import { SpaceChoices } from "./SpaceChoices";

/** Moves a memory file to another Space. It arrives there as private. */
export function MoveSheet({ open, file, onClose, onMoved }: { open: boolean; file?: MemoryFileRecord; onClose: () => void; onMoved?: (file: MemoryFileRecord) => void }) {
  const [target, setTarget] = useState<string>();
  const [path, setPath] = useState("");
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setTarget(undefined);
      setPath(file?.path ?? "");
    }
  }
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="Move to another Space"
      body="The file arrives as private, so only you and your Bots can read it there until you make it public."
      confirm="Move as private"
      disabled={!target || !path.trim()}
      onConfirm={async () => {
        if (!file || !target) return;
        const moved = await useMemory.getState().moveFile(file.id, { target_space_id: target, target_path: path.trim().replace(/^\/+/, ""), expected_version: file.version });
        onMoved?.(moved);
      }}
    >
      <Field label="File path there" value={path} autoCapitalize="none" autoCorrect={false} onChangeText={setPath} />
      <View className="-mx-3"><SpaceChoices value={target} except={file?.departed_at ? undefined : file?.space_id} onPick={setTarget} /></View>
    </ConfirmSheet>
  );
}
