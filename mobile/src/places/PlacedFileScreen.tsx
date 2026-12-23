import { afterSheet, Button, EmptyState, FileKindMark, IconButton, Notice, PageHeader, ProgressRow } from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { Ellipsis, Redo2, Share, Undo2 } from "lucide-react-native";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { View } from "react-native";
import { FrameContext, type EditFrame } from "@/library/edit/frame";
import { FileContents } from "@/library/FileContents";
import { agoText, titleOf } from "@/library/kinds";
import { useBack } from "@/shell/back";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { useClashes } from "./ClashSheet";
import { startCopy, startDuplicate, type OpenPlace } from "./copies";
import { CopyRows } from "./CopyRows";
import type { FileKeeper } from "./file_keeper";
import { FileSheets, type FarAct, type FilesStep } from "./FileSheets";
import { useFilePlaces, usePlaceAt } from "./file_places";
import { bytesText, farText, keyOf, markOf, shownAs, type Step } from "./file_words";
import { holdOpened } from "./phone_cache";
import type { Brought, PhoneFile } from "./source";
import { useFileKeeper } from "./use_file_keeper";
import { asProblem } from "./use_folder";

/** A file larger than this is brought from a computer only when the person says so. */
const large = 100_000_000;
/** Text is read whole, so longer files only go to other apps. */
const mostText = 20_000_000;

/** A file from Files, with its contents. */
export function PlacedFileScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { placeId, file, trail } = useRoute<RouteProp<Pages, "PlacedFile">>().params;
  const now = usePlaceAt(placeId);
  // An open file keeps the place it was opened from, so a change to the list of places can't lose an edit.
  const [at] = useState(now);
  if (!at)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title={file.name} onBack={navigation.goBack} />
        <EmptyState title="This folder isn't in Files any more" />
      </View>
    );
  return <FilePage at={at} opened={file} trail={trail} />;
}

type Trouble = { message: string; changed: boolean };

function FilePage({ at, opened, trail }: { at: OpenPlace; opened: PhoneFile; trail: readonly Step[] }) {
  const { place } = at;
  const navigation = useNavigation<PagesNavigation>();
  const { places, sourceOf } = useFilePlaces();
  const [file, setFile] = useState(opened);
  const [step, setStep] = useState<FilesStep>();
  const [frame, setFrame] = useState<EditFrame>();
  const [trouble, setTrouble] = useState<Trouble>();
  const [keeping, setKeeping] = useState(false);
  const keeper = useRef<FileKeeper>(undefined);
  const { askThen, clashSheet } = useClashes();
  const editing = Boolean(frame);
  useBack(editing, () => frame?.done());
  // Dragging a selection sideways must not also swipe the page away. The screen's edge still does.
  useLayoutEffect(() => navigation.setOptions({ fullScreenGestureEnabled: !editing }), [editing, navigation]);

  /** What leaves this page takes the last change with it. While that isn't saved the page says so, and nothing leaves. */
  const go = (act: (saved: PhoneFile) => void) => void (keeper.current?.saved() ?? Promise.resolve(file)).then((saved) => saved && act(saved));
  const misty = places.find((item) => item.kind === "misty");
  const act = (what: FarAct) =>
    go((saved) => {
      if (what === "duplicate") startDuplicate(at, [saved]);
      if (what === "save" && misty) {
        const to = { place: misty, source: sourceOf(misty) };
        void askThen([saved], to, misty.root, misty.name, (goes) => startCopy(at, goes.files, to, misty.root, misty.name, "copy", goes.over));
      }
      // A moved file isn't here any more, so its page gives way to the question.
      if (what === "move") navigation.replace("PickFolder", { placeId: place.id, files: [saved], how: what });
      if (what === "copy") navigation.navigate("PickFolder", { placeId: place.id, files: [saved], how: what });
    });
  const both = async () => {
    setKeeping(true);
    await keeper.current?.both();
    setKeeping(false);
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={file.name}
        line={trouble && !trouble.changed ? trouble.message : [place.name, file.modifiedAt > 0 ? agoText(file.modifiedAt) : ""].filter(Boolean).join(", ")}
        leading={<FileKindMark bare kind={markOf(file)} />}
        onBack={navigation.goBack}
        actions={
          frame ? (
            <>
              <IconButton label="Undo" icon={Undo2} disabled={!frame.canUndo} onPress={frame.undo} />
              <IconButton label="Redo" icon={Redo2} disabled={!frame.canRedo} onPress={frame.redo} />
              <Button label="Done" variant="primary" className="mr-1 ml-1" onPress={frame.done} />
            </>
          ) : (
            <>
              <IconButton label="Share" icon={Share} onPress={() => go(() => setStep("share"))} />
              <IconButton label="More" icon={Ellipsis} onPress={() => setStep("menu")} />
            </>
          )
        }
      />
      {trouble?.changed ? (
        <Notice
          className="mx-3 my-2"
          tone="error"
          message={`${trouble.message} Yours can be kept as a copy next to it.`}
          action={keeping ? undefined : { label: "Keep both", onPress: () => void both() }}
        />
      ) : null}
      <FrameContext value={setFrame}>
        <Bring at={at} file={opened} trail={trail} keeper={keeper} onSaved={setFile} onTrouble={setTrouble} onShare={() => setStep("share")} />
      </FrameContext>
      <CopyRows last />
      {clashSheet}
      <FileSheets
        at={at}
        files={[file]}
        step={step}
        onStep={setStep}
        onAct={act}
        onRenamed={(renamed) => {
          keeper.current?.follow(renamed);
          setFile(renamed);
        }}
        onRemoved={() => {
          keeper.current?.drop();
          // Trying again can end after the person has gone on to another page.
          afterSheet(() => navigation.isFocused() && navigation.goBack());
        }}
      />
    </View>
  );
}

type BringProps = {
  at: OpenPlace;
  /** What it was when the page opened. */
  file: PhoneFile;
  trail: readonly Step[];
  keeper: React.RefObject<FileKeeper | undefined>;
  onSaved: (file: PhoneFile) => void;
  onTrouble: (trouble?: Trouble) => void;
  onShare: () => void;
};

/** Brings the contents to this phone, showing how far they are, and then shows them. */
function Bring(props: BringProps) {
  const { at: { place, source }, file, onShare } = props;
  const [first] = useState(file);
  const shown = shownAs(first.name);
  const far = place.kind === "computer";
  const [asked, setAsked] = useState(!far || first.size <= large);
  const [part, setPart] = useState({ done: 0, total: first.size });
  const [here, setHere] = useState<Brought>();
  const [problem, setProblem] = useState<string>();
  const [tries, setTries] = useState(0);
  const [slow, setSlow] = useState(false);
  const turn = useRef<AbortController>(undefined);
  const long = shown === "text" || shown === "markdown" ? first.size > mostText : false;
  const wanted = asked && !long && shown !== "none";
  const share = { label: "Share", onPress: onShare };

  useEffect(() => {
    if (!wanted) return;
    const now = new AbortController();
    turn.current = now;
    const timer = setTimeout(() => setSlow(true), 400);
    source
      .contents(first, (done, total) => !now.signal.aborted && setPart({ done, total }), now.signal)
      .then((brought) => !now.signal.aborted && setHere(brought))
      .catch((error: unknown) => !now.signal.aborted && setProblem(asProblem(error).message))
      .finally(() => clearTimeout(timer));
    return () => {
      clearTimeout(timer);
      now.abort();
    };
  }, [first, source, tries, wanted]);

  if (shown === "none") return <EmptyState title="Misty can't show this kind of file yet" line="Share it to open it in another app." action={share} />;
  if (long) return <EmptyState title="This file is too long to show here" line="Share it to open it in another app." action={share} />;
  if (!asked)
    return (
      <EmptyState
        title={`This file is ${bytesText(first.size)}`}
        line={`Opening it brings all of it from ${place.name} to this phone.`}
        action={{ label: "Open it", onPress: () => setAsked(true) }}
      />
    );
  if (problem)
    return (
      <EmptyState
        title="This file couldn't be opened"
        line={problem}
        action={{
          label: "Try again",
          onPress: () => {
            setProblem(undefined);
            setSlow(false);
            setTries((count) => count + 1);
          },
        }}
      />
    );
  if (here) return <PlacedContents {...props} file={here.file} uri={here.uri} />;
  if (!slow) return <View className="flex-1" />;
  return (
    <View className="flex-1 justify-center">
      <ProgressRow
        label={`Opening “${first.name}”`}
        line={farText(first, part)}
        part={part.total ? part.done / part.total : undefined}
        end={
          far
            ? {
                label: "Stop",
                onPress: () => {
                  turn.current?.abort();
                  setProblem("You stopped it before all of it was here.");
                },
              }
            : undefined
        }
      />
    </View>
  );
}

function PlacedContents({ at: { place, source }, file, trail, keeper, uri, onSaved, onTrouble, onShare }: BringProps & { uri: string }) {
  const keep = useFileKeeper(place, source, file, trail, { onSaved, onProblem: onTrouble });
  useEffect(() => {
    keeper.current = keep;
  }, [keep, keeper]);
  useEffect(() => holdOpened(uri), [uri]);
  const contents = useCallback(() => Promise.resolve(uri), [uri]);
  return (
    <FileContents
      name={file.name}
      shown={shownAs(file.name)}
      contents={contents}
      pictures={keyOf(`${place.id}\n${file.path}\n${file.size}\n${file.modifiedAt}`)}
      keep={source.save && !file.readOnly ? keep : undefined}
      // A board here has only what is in its own file. Links to a Library stay in the Library.
      board={{ id: file.path, title: titleOf(file.name), canvases: () => [] }}
      share={{ label: "Share", onPress: onShare }}
    />
  );
}
