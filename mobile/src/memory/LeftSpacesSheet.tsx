import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import { formatMoveDeadline } from "@misty/work/memory/memory_words";
import { BottomSheet, Button, GroupRow, Notice, RowGroup, SectionHeading, Text } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useChats } from "@/model/chat_store";
import { useMemory } from "@/model/memory_store";
import { SpaceChoices } from "./SpaceChoices";

/** Memory files of Spaces I left: they go to another Space, or to the trash. */
export function LeftSpacesSheet({ open, files, onClose }: { open: boolean; files: MemoryFileRecord[]; onClose: () => void }) {
  const spaces = useChats((state) => state.spaces);
  const [picked, setPicked] = useState<string>();
  const { doing, problem, run } = useDoing();
  const target = picked ?? spaces[0]?.id;
  const [now] = useState(() => Date.now());
  const move = (file: MemoryFileRecord) =>
    void run(`move:${file.id}`, () => useMemory.getState().moveFile(file.id, { target_space_id: target!, target_path: file.path, expected_version: file.version }));
  return (
    <BottomSheet full open={open} onClose={onClose} title="Move files from left Spaces">
      <View className="gap-3 pb-4">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        <Text tone="muted" className="px-4">Choose a Space to move these files as private within 30 days, or move them to the trash.</Text>
        <SectionHeading title="Destination Space" />
        <SpaceChoices value={target} onPick={setPicked} />
        <SectionHeading title="Files" count={files.length} />
        <RowGroup>
          {files.map((file) => (
            <GroupRow
              key={file.id}
              label={file.path}
              line={formatMoveDeadline(file.move_deadline_at, now)}
              end={
                <View className="flex-row items-center gap-1">
                  <Button size="sm" variant="quiet" label="Trash" busy={doing === `trash:${file.id}`} disabled={Boolean(doing)} onPress={() => void run(`trash:${file.id}`, () => useMemory.getState().trashFile(file.id, file.version))} />
                  <Button size="sm" label="Move" busy={doing === `move:${file.id}`} disabled={!target || Boolean(doing)} onPress={() => move(file)} />
                </View>
              }
            />
          ))}
        </RowGroup>
      </View>
    </BottomSheet>
  );
}
