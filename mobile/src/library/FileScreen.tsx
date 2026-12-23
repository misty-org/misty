import { Button, EmptyState, FileKindMark, IconButton, PageHeader } from "@misty/ui-native";
import { useIsFocused, useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { Clock, Ellipsis, Redo2, Undo2 } from "lucide-react-native";
import { useLayoutEffect, useState } from "react";
import { View } from "react-native";
import { me, useChats } from "@/model/chat_store";
import { latest, useLibrary } from "@/model/library_store";
import type { FileVersion, LibraryFile } from "@/model/library_types";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { contentsOf } from "./contents";
import { FrameContext, type EditFrame } from "./edit/frame";
import { useKeeper } from "./edit/keeper";
import { FileContents } from "./FileContents";
import { FileSheets, shareFile, type FileStep } from "./FileSheets";
import { agoText, kindOf, shownWith, titleOf } from "./kinds";
import { libraryBoard } from "./library_board";

/** A file from the Library, as it is now or as it was in an older version. */
export function FileScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { id, version: asked } = useRoute<RouteProp<Pages, "File">>().params;
  const file = useLibrary((state) => state.files.find((item) => item.id === id));
  const restore = useLibrary((state) => state.restore);
  const people = useChats((state) => state.people);
  const [step, setStep] = useState<FileStep>();
  /** The contents this page saved last. It already shows them, so they aren't opened again. */
  const [mine, setMine] = useState<string>();
  const [opened, setOpened] = useState<string>();
  const focused = useIsFocused();
  /** Decided once: a page of the latest version stays on it while newer ones are made. */
  const [old] = useState(() => asked !== undefined && file !== undefined && asked !== latest(file).version);
  const [frame, setFrame] = useState<EditFrame>();
  const [problem, setProblem] = useState<string>();
  const editing = !!frame;
  useBack(editing, () => frame?.done());
  // Dragging a selection or a shape sideways must not also swipe the page away. The screen's edge still does.
  useLayoutEffect(() => navigation.setOptions({ fullScreenGestureEnabled: !editing }), [editing, navigation]);
  if (!file) return <View className="flex-1 bg-charcoal-bg"><PageHeader title="File" onBack={navigation.goBack} /><EmptyState title="This file was deleted" /></View>;

  const now = latest(file);
  const shown = (old ? file.versions.find((item) => item.version === asked) : now) ?? now;
  // The same file can be open further back too. What another page saved is opened when this one is seen again.
  const contents = `${now.version} ${now.source}`;
  if (!old && opened !== contents && mine !== contents && (focused || !opened)) setOpened(contents);
  const saver = shown.savedBy === me ? "You" : (people.find((person) => person.id === shown.savedBy)?.name ?? "Someone");
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={titleOf(file.name)}
        line={problem ?? `${old ? `Version ${shown.version}, ` : ""}${saver}, ${agoText(shown.at)}`}
        leading={<FileKindMark bare kind={kindOf(file.name)} />}
        onBack={navigation.goBack}
        actions={
          old ? (
            <Button
              label="Restore"
              variant="primary"
              className="mr-1"
              onPress={() => {
                restore(file.id, shown.version);
                navigation.goBack();
              }}
            />
          ) : frame ? (
            <>
              <IconButton label="Undo" icon={Undo2} disabled={!frame.canUndo} onPress={frame.undo} />
              <IconButton label="Redo" icon={Redo2} disabled={!frame.canRedo} onPress={frame.redo} />
              <Button label="Done" variant="primary" className="mr-1 ml-1" onPress={frame.done} />
            </>
          ) : (
            <>
              <IconButton label="Versions" icon={Clock} onPress={() => setStep("versions")} />
              <IconButton label="More" icon={Ellipsis} onPress={() => setStep("menu")} />
            </>
          )
        }
      />
      <FrameContext value={setFrame}>
        <VersionContents
          key={old ? `old-${shown.version}` : `now-${opened}`}
          file={file}
          version={shown}
          onSaved={old ? undefined : (version, uri) => setMine(`${version} ${uri}`)}
          onUnsaved={setProblem}
        />
      </FrameContext>
      <FileSheets
        file={file}
        step={step}
        onStep={setStep}
        onVersion={(version) => version.version !== now.version && navigation.push("File", { id: file.id, version: version.version })}
        onDeleted={navigation.goBack}
      />
    </View>
  );
}

/** One version's contents, saved as a new version when they are changed. Without `onSaved` it is only read. */
export function VersionContents({
  file,
  version,
  onSaved,
  onUnsaved,
}: {
  file: LibraryFile;
  version: FileVersion;
  /** Given when it can be changed. */
  onSaved?: (version: number, uri: string) => void;
  onUnsaved?: (problem?: string) => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  // What it opened with. The file's name can change while it is open.
  const [first] = useState({ name: file.name, version });
  const keeper = useKeeper(file.id, first.name, onSaved, onUnsaved);
  return (
    <FileContents
      name={first.name}
      shown={shownWith(first.name)}
      contents={() => contentsOf(first.version)}
      pictures={`${file.id}-${first.version.version}-${first.version.at}`}
      keep={onSaved ? keeper : undefined}
      board={libraryBoard(file, (id) => navigation.push("File", { id }))}
      share={version.source === undefined ? undefined : { label: "Share a copy", onPress: () => void shareFile(file, version) }}
    />
  );
}
