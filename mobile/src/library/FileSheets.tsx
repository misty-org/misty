import { afterSheet, ActionSheet, ConfirmSheet, Field } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import * as Sharing from "expo-sharing";
import { File, Paths } from "expo-file-system";
import { Clock, Info, PencilLine, Share, Trash2, Upload } from "lucide-react-native";
import { useState } from "react";
import { reasonOf } from "@/model/reason";
import { latest, useLibrary, versionCount } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import type { PagesNavigation } from "@/shell/pages";
import { contentsOf } from "./contents";
import { renamed, titleOf } from "./kinds";
import { useLibraryRights } from "./rights";
import { uploadVersion } from "./upload";

export type FileStep = "menu" | "rename" | "delete";

/** Hands a copy to another app, under the name it has in the Library. */
export async function shareFile(file: LibraryFile, version = latest(file)) {
  const from = new File(await contentsOf(file, version));
  const copy = new File(Paths.cache, file.name.replace(/\//g, "-"));
  if (copy.exists) copy.delete();
  await from.copy(copy);
  await Sharing.shareAsync(copy.uri);
}

/** What can be done with a file: the menu, and the step picked in it. */
export function FileSheets({
  file,
  step,
  onStep,
  onProblem,
  onDeleted,
}: {
  file: LibraryFile;
  step?: FileStep;
  onStep: (step?: FileStep) => void;
  /** Says why something didn't work, or takes that back. */
  onProblem: (problem?: string) => void;
  onDeleted?: () => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const { rename, remove } = useLibrary();
  const { canWrite, canDelete } = useLibraryRights(file.spaceId);
  const close = () => onStep(undefined);
  // iOS won't raise a sheet while another is leaving, so a step waits for the menu to go.
  const next = (to: FileStep) => afterSheet(() => onStep(to));
  const later = (work: () => Promise<unknown>) =>
    afterSheet(async () => {
      onProblem(undefined);
      await work().catch((reason: unknown) => onProblem(reasonOf(reason)));
    });
  return (
    <>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label={titleOf(file.name)}
        rows={[
          { label: "Details", icon: Info, onPress: () => navigation.navigate("FileDetails", { id: file.id }) },
          { label: "Activity", icon: Clock, detail: String(versionCount(file)), onPress: () => navigation.navigate("FileDetails", { id: file.id, tab: "activity" }) },
          { label: "Share a copy", icon: Share, onPress: () => later(() => shareFile(file)) },
          ...(canWrite
            ? [
                { label: "Upload new version", icon: Upload, onPress: () => later(() => uploadVersion(file)) },
                { label: "Rename", icon: PencilLine, onPress: () => next("rename") },
              ]
            : []),
          ...(canDelete(file) ? [{ label: "Delete", icon: Trash2, danger: true, onPress: () => next("delete") }] : []),
        ]}
      />
      <RenameSheet
        key={`${file.id}-${step === "rename"}`}
        open={step === "rename"}
        name={file.name}
        onClose={close}
        onRename={(name) => rename(file.id, name)}
      />
      <ConfirmSheet
        open={step === "delete"}
        onClose={close}
        title={`Delete “${titleOf(file.name)}”?`}
        body="It and all its versions are deleted for everyone in this Space. This can’t be undone."
        confirm="Delete"
        danger
        onConfirm={async () => {
          await remove(file.id);
          onDeleted?.();
        }}
      />
    </>
  );
}

function RenameSheet({ open, name, onClose, onRename }: { open: boolean; name: string; onClose: () => void; onRename: (name: string) => Promise<void> }) {
  const [title, setTitle] = useState(titleOf(name));
  return (
    <ConfirmSheet open={open} onClose={onClose} title="Rename" confirm="Rename" disabled={!title.trim()} onConfirm={() => onRename(renamed(name, title))}>
      {(submit) => <Field autoFocus selectTextOnFocus label="Name" value={title} onChangeText={setTitle} onSubmitEditing={submit} returnKeyType="done" />}
    </ConfirmSheet>
  );
}
