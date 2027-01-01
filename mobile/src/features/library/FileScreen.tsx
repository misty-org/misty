import { Button, EmptyState, FileKindMark, IconButton, Notice, PageHeader } from "@misty-ui/mobile";
import type { RoomPerson } from "@misty/live/realtime/roomPeople";
import { useIsFocused, useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { Clock, Ellipsis, MessageSquare, Redo2, Undo2 } from "lucide-react-native";
import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Faces } from "@/features/spaces/chats/Face";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { latest, useLibrary } from "@/state/libraryStore";
import type { FileVersion, LibraryFile } from "@/state/libraryTypes";
import { useBack } from "@/app/shell/back";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import type { FileRoom } from "./BoardViewer";
import { contentsOf } from "./contents";
import { FrameContext, type EditFrame } from "./edit/frame";
import { useKeeper } from "./edit/keeper";
import { useOfficeRoom } from "./edit/officeRoom";
import { FileContents } from "./FileContents";
import { FileSheets, shareFile, type FileStep } from "./FileSheets";
import { agoText, kindOf, shownWith, titleOf } from "./kinds";
import { libraryBoard } from "./libraryBoard";
import { useLibraryRights, useNamed } from "./rights";

/** A file from the Library, as it is now or as it was in an older version. */
export function FileScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { id } = useRoute<RouteProp<Pages, "File">>().params;
  const file = useLibrary((state) => state.files.find((item) => item.id === id));
  if (!file)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="File" onBack={navigation.goBack} />
        <EmptyState title="This file was deleted" />
      </View>
    );
  return <FilePage file={file} />;
}

function FilePage({ file }: { file: LibraryFile }) {
  const navigation = useNavigation<PagesNavigation>();
  const { version: asked } = useRoute<RouteProp<Pages, "File">>().params;
  const restore = useLibrary((state) => state.restore);
  const loadVersions = useLibrary((state) => state.loadVersions);
  const { canWrite } = useLibraryRights(file.spaceId);
  const everyone = useChats((state) => state.people);
  const now = latest(file);
  /** Decided once: a page of the latest version stays on it while newer ones are made. */
  const [old] = useState(asked !== undefined && asked !== now.version);
  const [step, setStep] = useState<FileStep>();
  /** The version whose contents are open, and the last one this page saved, which it already shows. */
  const [opened, setOpened] = useState({ version: now.version, count: 0 });
  const [mine, setMine] = useState<number>();
  const [frame, setFrame] = useState<EditFrame>();
  const [unsaved, setUnsaved] = useState<string>();
  const [people, setPeople] = useState<RoomPerson[]>([]);
  const [live, setLive] = useState(false);
  const [notice, setNotice] = useState<string>();
  const { doing, problem, setProblem, run } = useDoing();
  const focused = useIsFocused();
  const editing = Boolean(frame);
  useBack(editing, () => frame?.done());
  // Dragging a selection or a shape sideways must not also swipe the page away. The screen's edge still does.
  useLayoutEffect(
    () => navigation.setOptions({ fullScreenGestureEnabled: !editing }),
    [editing, navigation],
  );
  useEffect(() => {
    // An older version's contents and who saved it are only in the list of versions.
    void loadVersions(file.id).catch(() => undefined);
  }, [file.id, loadVersions]);

  // A version saved here is known a moment before the list has it.
  const behind =
    !old &&
    (mine === undefined
      ? opened.version !== now.version
      : mine !== now.version && file.versions.some((item) => item.version === mine));
  // Someone else's version is opened when nothing here would be lost by it. In a live board their changes are already in it.
  if (behind && focused && !editing && !unsaved && !live) {
    setOpened({ version: now.version, count: opened.count + 1 });
    setMine(undefined);
    setNotice(undefined);
  }
  const shown = (old ? file.versions.find((item) => item.version === asked) : now) ?? now;
  const saver = useNamed(shown.savedBy) ?? "Someone";
  const openedNow = file.versions.find((item) => item.version === opened.version) ?? now;
  const said =
    problem ??
    unsaved ??
    notice ??
    (behind && editing && !live
      ? `${saver} saved a newer version. It stays in the activity when yours is saved after it.`
      : undefined);
  const dismiss = () => {
    setProblem(undefined);
    setNotice(undefined);
  };
  const activity = () => navigation.navigate("FileDetails", { id: file.id, tab: "activity" });
  const faces = people.map(
    (person) =>
      everyone.find((item) => item.id === (person.userId ?? person.agentId)) ?? {
        id: person.key,
        name: person.name,
        presence: "offline" as const,
      },
  );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={titleOf(file.name)}
        line={`${old ? `Version ${shown.version}, ` : ""}${saver}, ${agoText(shown.at)}`}
        leading={<FileKindMark bare kind={kindOf(file.name)} emoji={file.icon} />}
        onBack={navigation.goBack}
        actions={
          <>
            {faces.length && !old ? (
              <Faces
                people={faces}
                label={`Also in this file: ${people.map((person) => person.name).join(", ")}`}
              />
            ) : null}
            {old ? (
              canWrite && shown.version !== now.version ? (
                <Button
                  label={doing ? "Restoring" : "Restore"}
                  variant="primary"
                  className="mr-1"
                  disabled={Boolean(doing)}
                  onPress={() =>
                    void run("restore", async () => {
                      await restore(file.id, shown.version);
                      navigation.goBack();
                    })
                  }
                />
              ) : null
            ) : frame ? (
              <>
                <IconButton
                  label="Undo"
                  icon={Undo2}
                  disabled={!frame.canUndo}
                  onPress={frame.undo}
                />
                <IconButton
                  label="Redo"
                  icon={Redo2}
                  disabled={!frame.canRedo}
                  onPress={frame.redo}
                />
                <Button label="Done" variant="primary" className="mr-1 ml-1" onPress={frame.done} />
              </>
            ) : (
              <>
                <IconButton
                  label="Comments"
                  icon={MessageSquare}
                  onPress={() => setStep("comments")}
                />
                <IconButton label="Activity" icon={Clock} onPress={activity} />
                <IconButton label="More" icon={Ellipsis} onPress={() => setStep("menu")} />
              </>
            )}
          </>
        }
      />
      {said ? (
        <Notice
          tone={problem || unsaved ? "error" : "default"}
          message={said}
          action={problem || notice ? { label: "Dismiss", onPress: dismiss } : undefined}
          className="mx-3 mb-2"
        />
      ) : null}
      <FrameContext value={setFrame}>
        <VersionContents
          key={old ? `old-${shown.version}` : `now-${opened.count}`}
          file={file}
          version={old ? shown : openedNow}
          onSaved={old || !canWrite ? undefined : setMine}
          onUnsaved={setUnsaved}
          room={old ? undefined : { onPeople: setPeople, onLive: setLive, onNotice: setNotice }}
        />
      </FrameContext>
      <FileSheets
        file={file}
        step={step}
        onStep={setStep}
        onProblem={setProblem}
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
  room,
}: {
  file: LibraryFile;
  version: FileVersion;
  /** Given when it can be changed. */
  onSaved?: (version: number) => void;
  onUnsaved?: (problem?: string) => void;
  /** Given for the latest version, which others can have open too. */
  room?: Pick<FileRoom, "onPeople" | "onLive" | "onNotice">;
}) {
  const navigation = useNavigation<PagesNavigation>();
  // What it opened with. The file's name can change while it is open.
  const [first] = useState({ name: file.name, version, room });
  const shown = shownWith(first.name);
  const office = shown === "docs" || shown === "sheets" || shown === "slides" ? shown : undefined;
  const joined = first.room;
  const share = useOfficeRoom(
    joined && office ? { spaceId: file.spaceId, fileId: file.id, kind: office } : undefined,
    joined?.onPeople ?? alone,
  );
  const saved = (made: number, uri: string) => {
    onSaved?.(made);
    share(uri);
  };
  const keeper = useKeeper(file.id, first.name, saved, onUnsaved);
  const board = useMemo<FileRoom | undefined>(
    () =>
      joined && (shown === "page" || shown === "whiteboard")
        ? { spaceId: file.spaceId, fileId: file.id, ...joined }
        : undefined,
    [file.id, file.spaceId, joined, shown],
  );
  return (
    <FileContents
      name={first.name}
      shown={shown}
      contents={() => contentsOf(file, first.version)}
      pictures={`${file.id}-${first.version.version}-${first.version.at}`}
      keep={onSaved ? keeper : undefined}
      board={libraryBoard(file, (id) => navigation.push("File", { id }))}
      room={board}
      share={{ label: "Share a copy", onPress: () => void shareFile(file, version) }}
    />
  );
}

const alone = () => undefined;
