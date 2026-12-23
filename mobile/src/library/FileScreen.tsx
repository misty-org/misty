import { Button, EmptyState, FileKindMark, IconButton, PageHeader } from "@misty/ui-native";
import { useIsFocused, useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { Clock, Ellipsis, Redo2, Undo2 } from "lucide-react-native";
import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import { ActivityIndicator, View } from "react-native";
import { me, useChats } from "@/model/chat_store";
import { latest, useLibrary } from "@/model/library_store";
import type { FileVersion, LibraryFile } from "@/model/library_types";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { OfficeFile } from "../../modules/office";
import { contentsOf } from "./contents";
import { BoardViewer } from "./BoardViewer";
import { DocViewer } from "./DocViewer";
import { FrameContext, type EditFrame } from "./edit/frame";
import { useKeeper } from "./edit/keeper";
import { FileSheets, shareFile, type FileStep } from "./FileSheets";
import { agoText, kindName, kindOf, shownWith, titleOf } from "./kinds";
import { ImageViewer, VideoViewer } from "./MediaViewer";
import { PdfViewer } from "./PdfViewer";
import { SheetViewer } from "./SheetViewer";
import { SlidesViewer } from "./SlidesViewer";
import { TextViewer } from "./TextViewer";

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
        <Contents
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

type Open = { uri: string; office?: OfficeFile };

/** Opens one version and shows it with what its kind needs. */
function Contents({
  file,
  version,
  onSaved,
  onUnsaved,
}: {
  file: LibraryFile;
  version: FileVersion;
  /** Given when it can be changed. */
  onSaved?: (version: number, uri: string) => void;
  onUnsaved: (problem?: string) => void;
}) {
  // What it opened with. Saving gives the file a new version, and that is not a reason to open it again.
  const [first] = useState({ name: file.name, version });
  const [open, setOpen] = useState<Open>();
  const [problem, setProblem] = useState<string>();
  const [slow, setSlow] = useState(false);
  const { changed, hold, flush } = useKeeper(file.id, first.name, onSaved, onUnsaved);
  const shown = shownWith(first.name);
  const fail = (error: unknown) => setProblem(error instanceof Error ? error.message : "This file couldn't be opened.");

  useEffect(() => {
    if (shown === "none") return;
    let wanted = true;
    let office: OfficeFile | undefined;
    const timer = setTimeout(() => setSlow(true), 400);
    (async () => {
      const uri = await contentsOf(first.version);
      if (shown === "docs" || shown === "sheets" || shown === "slides") {
        const made = await OfficeFile.open(shown, uri, first.name);
        if (!wanted) return void made.close();
        office = made;
      }
      if (wanted) setOpen({ uri, office });
    })().catch((error: unknown) => wanted && fail(error));
    return () => {
      wanted = false;
      clearTimeout(timer);
      // The last change goes into the open file and is saved from it, so it closes after that.
      void flush().then(() => office?.close()).catch(() => undefined);
    };
  }, [first, flush, shown]);

  const navigation = useNavigation();
  // Another page can open the same file next, and has to find the last change in it.
  useEffect(() => navigation.addListener("blur", () => void flush()), [flush, navigation]);

  const saves = Boolean(onSaved);
  const keep = useMemo(() => (saves ? { changed, hold, flush } : undefined), [changed, flush, hold, saves]);
  const share = version.source === undefined ? undefined : { label: "Share a copy", onPress: () => void shareFile(file, version) };
  if (shown === "none") return <EmptyState title="Misty can't show this kind of file yet" action={share} />;
  if (problem) return <EmptyState title={problem} action={share} />;
  if (!open) return <View className="flex-1 items-center justify-center">{slow ? <ActivityIndicator accessibilityLabel="Opening" /> : null}</View>;
  switch (shown) {
    case "docs":
      return <DocViewer doc={open.office as OfficeFile<"docs">} keep={keep} />;
    case "sheets":
      return <SheetViewer book={open.office as OfficeFile<"sheets">} plain={/\.[ct]sv$/i.test(first.name)} keep={keep} />;
    case "slides":
      return <SlidesViewer deck={open.office as OfficeFile<"slides">} format={/\.(ppsx|potx)$/i.exec(first.name)?.[1]?.toLowerCase() ?? "pptx"} keep={keep} />;
    case "pdf":
      return <PdfViewer uri={open.uri} name={`pdf-${file.id}-${first.version.version}-${first.version.at}`} onProblem={fail} />;
    case "image":
      return <ImageViewer uri={open.uri} name={titleOf(first.name)} />;
    case "canvas":
    case "whiteboard":
      return <BoardViewer file={file} uri={open.uri} kind={shown} keep={keep} onProblem={fail} />;
    case "video":
      return <VideoViewer uri={open.uri} />;
    default:
      return <TextViewer uri={open.uri} markdown={shown === "markdown"} prose={/\.(md|markdown|txt)$/i.test(first.name)} keep={keep} onProblem={fail} />;
  }
}
