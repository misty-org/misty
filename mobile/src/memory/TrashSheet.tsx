import type { MemoryFileRecord } from "@misty/work/memory/memory_file_types";
import { BottomSheet, Button, ConfirmSheet, EmptyState, GroupRow, Notice, RowGroup } from "@misty/ui-native";
import { RotateCcw } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useMemory } from "@/model/memory_store";

/** My memory files in the trash, to bring back or to delete for good. */
export function TrashSheet({ open, files, onClose }: { open: boolean; files: MemoryFileRecord[]; onClose: () => void }) {
  const { doing, problem, run } = useDoing();
  const [emptying, setEmptying] = useState(false);
  return (
    <>
      <BottomSheet
        open={open && !emptying}
        onClose={onClose}
        title="Trash"
        footer={
          files.length ? (
            <View className="px-3 pt-2"><Button size="lg" variant="danger" label="Empty trash" disabled={Boolean(doing)} onPress={() => setEmptying(true)} /></View>
          ) : undefined
        }
      >
        <View className="gap-3 pb-2">
          {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
          {files.length ? (
            <RowGroup note="Restored files always come back private. Files are deleted for good after 30 days in the trash.">
              {files.map((file) => (
                <GroupRow
                  key={file.id}
                  label={file.path}
                  end={<Button size="sm" icon={RotateCcw} label="Restore" busy={doing === file.id} disabled={Boolean(doing)} onPress={() => void run(file.id, () => useMemory.getState().restoreFromTrash(file))} />}
                />
              ))}
            </RowGroup>
          ) : (
            <EmptyState title="The trash is empty" line="Memory files you move to the trash stay here for 30 days." />
          )}
        </View>
      </BottomSheet>
      <ConfirmSheet
        open={open && emptying}
        onClose={() => setEmptying(false)}
        title="Empty memory trash?"
        body="Every trashed memory file and its version history will be permanently deleted."
        confirm="Empty trash"
        danger
        onConfirm={() => useMemory.getState().emptyTrash()}
      />
    </>
  );
}
