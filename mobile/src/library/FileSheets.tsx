import { afterSheet, ActionSheet, BottomSheet, Button, ChatRow, Text, TextField } from "@misty/ui-native";
import * as Sharing from "expo-sharing";
import { File, Paths } from "expo-file-system";
import { Clock, PencilLine, Share, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { Face } from "@/chats/Face";
import { me, useChats } from "@/model/chat_store";
import { latest, useLibrary } from "@/model/library_store";
import type { FileVersion, LibraryFile } from "@/model/library_types";
import { contentsOf } from "./contents";
import { agoText, renamed, sizeText, titleOf } from "./kinds";

export type FileStep = "menu" | "rename" | "versions" | "delete";

/** Hands a copy to another app, under the name it has in the Library. */
export async function shareFile(file: LibraryFile, version = latest(file)) {
  const from = new File(await contentsOf(version));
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
  onVersion,
  onDeleted,
}: {
  file: LibraryFile;
  step?: FileStep;
  onStep: (step?: FileStep) => void;
  onVersion: (version: FileVersion) => void;
  onDeleted?: () => void;
}) {
  const { rename, remove } = useLibrary();
  const close = () => onStep(undefined);
  // iOS won't raise a sheet while another is leaving, so a step waits for the menu to go.
  const next = (to: FileStep) => afterSheet(() => onStep(to));
  const onPhone = latest(file).source !== undefined;
  return (
    <>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label={titleOf(file.name)}
        rows={[
          { label: "Rename", icon: PencilLine, onPress: () => next("rename") },
          { label: "Versions", icon: Clock, detail: String(file.versions.length), onPress: () => next("versions") },
          ...(onPhone ? [{ label: "Share a copy", icon: Share, onPress: () => afterSheet(() => shareFile(file)) }] : []),
          { label: "Delete", icon: Trash2, danger: true, onPress: () => next("delete") },
        ]}
      />
      <RenameSheet
        key={`${file.id}-${step === "rename"}`}
        open={step === "rename"}
        name={file.name}
        onClose={close}
        onRename={(name) => {
          rename(file.id, name);
          close();
        }}
      />
      <VersionsSheet
        open={step === "versions"}
        file={file}
        onClose={close}
        onVersion={(version) => {
          close();
          onVersion(version);
        }}
      />
      <BottomSheet
        open={step === "delete"}
        onClose={close}
        title={`Delete “${titleOf(file.name)}”?`}
        footer={
          <View className="flex-row gap-2 px-3 pt-4">
            <Button size="lg" variant="quiet" label="Cancel" onPress={close} className="flex-1" />
            <Button
              size="lg"
              variant="danger"
              label="Delete"
              className="flex-1"
              onPress={() => {
                close();
                onDeleted?.();
                remove(file.id);
              }}
            />
          </View>
        }
      >
        <Text tone="muted" className="px-4">
          {file.versions.length > 1 ? `All ${file.versions.length} versions go too, for everyone in the Space.` : "It goes for everyone in the Space."}
        </Text>
      </BottomSheet>
    </>
  );
}

function RenameSheet({ open, name, onClose, onRename }: { open: boolean; name: string; onClose: () => void; onRename: (name: string) => void }) {
  const [title, setTitle] = useState(titleOf(name));
  const done = () => title.trim() && onRename(renamed(name, title));
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title="Rename"
      footer={
        <View className="flex-row gap-2 px-3 pt-4">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} className="flex-1" />
          <Button size="lg" variant="primary" label="Rename" disabled={!title.trim()} onPress={done} className="flex-1" />
        </View>
      }
    >
      <TextField autoFocus selectTextOnFocus label="Name" value={title} onChangeText={setTitle} onSubmitEditing={done} returnKeyType="done" className="mx-3" />
    </BottomSheet>
  );
}

function VersionsSheet({ open, file, onClose, onVersion }: { open: boolean; file: LibraryFile; onClose: () => void; onVersion: (version: FileVersion) => void }) {
  const people = useChats((state) => state.people);
  const now = latest(file).version;
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title="Versions"
      footer={<Button size="lg" variant="secondary" label="Close" onPress={onClose} className="mx-3 mt-2" />}
    >
      {[...file.versions].reverse().map((version) => {
        const person = people.find((item) => item.id === version.savedBy);
        return (
          <ChatRow
            key={version.version}
            face={person ? <Face person={person} /> : null}
            name={version.version === now ? "Latest" : `Version ${version.version}`}
            line={`${version.savedBy === me ? "You" : (person?.name ?? "Someone")}, ${sizeText(version.size)}`}
            when={agoText(version.at)}
            onPress={() => onVersion(version)}
          />
        );
      })}
    </BottomSheet>
  );
}
