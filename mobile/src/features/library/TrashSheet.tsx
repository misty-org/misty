import {
  afterSheet,
  ActionSheet,
  BottomSheet,
  Button,
  ConfirmSheet,
  EmptyState,
  FileKindMark,
  Notice,
  OptionRow,
  Spinner,
} from "@misty-ui/mobile";
import { RotateCcw, Trash2 } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { reasonOf } from "@/state/reason";
import { useLibrary } from "@/state/libraryStore";
import type { LibraryFile } from "@/state/libraryTypes";
import { kindName, kindOf, titleOf } from "./kinds";
import { useLibraryRights } from "./rights";

/** What was moved to Trash in a Space. It is deleted for good after 30 days. */
export function TrashSheet({
  spaceId,
  open,
  onClose,
}: {
  spaceId: string;
  open: boolean;
  onClose: () => void;
}) {
  const loadTrash = useLibrary((state) => state.loadTrash);
  const putBack = useLibrary((state) => state.putBack);
  const remove = useLibrary((state) => state.remove);
  const { canDelete } = useLibraryRights(spaceId);
  const [files, setFiles] = useState<LibraryFile[]>();
  const [problem, setProblem] = useState<string>();
  const [picked, setPicked] = useState<{ file: LibraryFile; step?: "menu" | "delete" }>();
  const load = useCallback(() => {
    setProblem(undefined);
    return loadTrash(spaceId).then(setFiles, (reason: unknown) => setProblem(reasonOf(reason)));
  }, [loadTrash, spaceId]);
  useEffect(() => {
    if (open) void load();
  }, [load, open]);
  const step = picked?.step;
  const close = () => setPicked((now) => now && { file: now.file });
  // A page goes and comes back with its notebook.
  const shown = files?.filter(
    (file) => !files.some((item) => item.notebook && item.id === file.notebookId),
  );
  return (
    <>
      <BottomSheet
        full
        open={open && !step}
        onClose={onClose}
        title="Trash"
        footer={
          <Button
            size="lg"
            variant="primary"
            label="Done"
            onPress={onClose}
            className="mx-3 mt-2"
          />
        }
      >
        {problem ? (
          <Notice
            tone="error"
            className="mx-3 mb-2"
            message={problem}
            action={{ label: "Try again", onPress: () => void load() }}
          />
        ) : null}
        {shown?.map((file) => (
          <OptionRow
            key={file.id}
            mark={<FileKindMark bare kind={kindOf(file.name)} emoji={file.icon} />}
            label={titleOf(file.name)}
            line={kindName(file.name)}
            disabled={!canDelete(file)}
            onPress={() => setPicked({ file, step: "menu" })}
          />
        ))}
        {shown ? (
          shown.length ? null : (
            <EmptyState
              title="Trash is empty"
              line="What you move here can be put back for 30 days."
            />
          )
        ) : problem ? null : (
          <View className="items-center pt-10">
            <Spinner label="Loading Trash" />
          </View>
        )}
      </BottomSheet>
      {picked ? (
        <>
          <ActionSheet
            open={step === "menu"}
            onClose={close}
            label={titleOf(picked.file.name)}
            rows={[
              {
                label: "Put back",
                icon: RotateCcw,
                onPress: () =>
                  void putBack(picked.file).then(load, (reason: unknown) =>
                    setProblem(reasonOf(reason)),
                  ),
              },
              {
                label: "Delete for good",
                icon: Trash2,
                danger: true,
                onPress: () => afterSheet(() => setPicked({ file: picked.file, step: "delete" })),
              },
            ]}
          />
          <ConfirmSheet
            open={step === "delete"}
            onClose={close}
            title={`Delete “${titleOf(picked.file.name)}” for good?`}
            body={`It${picked.file.notebook ? " and the pages in it are" : " is"} deleted for everyone, with every version. This can’t be undone.`}
            confirm="Delete"
            danger
            onConfirm={async () => {
              await remove(picked.file);
              await load();
            }}
          />
        </>
      ) : null}
    </>
  );
}
