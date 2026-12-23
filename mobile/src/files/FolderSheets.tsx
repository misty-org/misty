import { inFolder, type WorkspaceEntry, type WorkspaceFileChange } from "@misty/work/files/workspace_files";
import { ConfirmSheet, TextField } from "@misty/ui-native";
import { useState } from "react";
import { askWorkspace } from "@/model/asked";

export type FolderStep =
  | { do: "new" | "createFile" | "createFolder" }
  | { do: "menu" | "rename" | "duplicate" | "trash"; entry: WorkspaceEntry };

const named = {
  createFile: { title: "New file", label: "File name", confirm: "Create" },
  createFolder: { title: "New folder", label: "Folder name", confirm: "Create" },
  rename: { title: "Rename", label: "Name", confirm: "Rename" },
};

/** What changes a folder: naming something new, renaming, copying, and moving to the Trash. */
export function FolderSheets({
  workspaceId,
  folder,
  step,
  onStep,
  onMade,
}: {
  workspaceId: string;
  folder: string;
  step?: FolderStep;
  onStep: (step?: FolderStep) => void;
  /** A new file, to open it. */
  onMade: (path: string) => void;
}) {
  const [name, setName] = useState("");
  // What a sheet says stays while it leaves.
  const [shown, setShown] = useState<FolderStep>();
  if (step && step !== shown) {
    setShown(step);
    setName(step.do === "rename" ? step.entry.name : "");
  }
  const close = () => onStep(undefined);
  const change = (what: WorkspaceFileChange) => askWorkspace(workspaceId, "workspace.files.change", { change: what });
  const naming = shown && shown.do in named ? shown : undefined;
  const words = named[(naming?.do ?? "createFile") as keyof typeof named];
  const entry = shown && "entry" in shown ? shown.entry : undefined;
  const what = entry?.isDir ? "folder" : "file";
  const on = { path: inFolder(folder, entry?.name ?? ""), expected: entry?.revision ?? "" };
  const next = name.trim();
  return (
    <>
      <ConfirmSheet
        open={step !== undefined && step === naming}
        onClose={close}
        title={words.title}
        confirm={words.confirm}
        disabled={!next || next === entry?.name}
        onConfirm={async () => {
          if (naming?.do === "rename") return void (await change({ action: "rename", ...on, name: next }));
          const path = inFolder(folder, next);
          await change({ action: naming?.do === "createFolder" ? "createFolder" : "createFile", path });
          if (naming?.do === "createFile") onMade(path);
        }}
      >
        {(submit) => <TextField label={words.label} value={name} onChangeText={setName} autoFocus autoCapitalize="none" autoCorrect={false} spellCheck={false} returnKeyType="done" submitBehavior="submit" onSubmitEditing={submit} />}
      </ConfirmSheet>
      <ConfirmSheet
        open={step?.do === "duplicate"}
        onClose={close}
        title={`Duplicate ${entry?.name ?? ""}?`}
        body={`A copy of this ${what} is made next to it on the computer.`}
        confirm="Duplicate"
        onConfirm={() => change({ action: "duplicate", ...on })}
      />
      <ConfirmSheet
        open={step?.do === "trash"}
        onClose={close}
        title={`Move ${entry?.name ?? ""} to the Trash?`}
        body={`The ${what} goes to the Trash on the computer it is on, where it can be put back.`}
        confirm="Move to Trash"
        danger
        onConfirm={() => change({ action: "trash", ...on })}
      />
    </>
  );
}
