import { EmptyState, Spinner } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { onAndroid } from "@/app/shell/thisPhone";
import { OfficeFile } from "../../../modules/office";
import { BoardViewer, type BoardPlace, type FileRoom } from "./BoardViewer";
import { shownAs } from "./contents";
import { DocViewer } from "./DocViewer";
import type { Keeper } from "./edit/keeper";
import { titleOf, type Shown } from "./kinds";
import { ImageViewer } from "./ImageViewer";
import { PdfViewer } from "./PdfViewer";
import { SheetViewer } from "./SheetViewer";
import { SlidesViewer } from "./SlidesViewer";
import { TextViewer } from "./TextViewer";
import { VideoViewer } from "./VideoViewer";
import { WebmViewer } from "./WebmViewer";

type Open = { uri: string; as: Shown; office?: OfficeFile };
type Opening = {
  name: string;
  /** What it is shown with. */
  shown: Shown;
  /** Brings the contents to this phone and gives their address. */
  contents: () => Promise<string>;
  /** Names the pictures drawn of its pages. Other contents need another name. */
  pictures: string;
};

/** Opens a file once and shows it with what its kind needs. Give other contents another `key`. */
export function FileContents({
  keep,
  board,
  room,
  share,
  ...opening
}: Opening & {
  /** Given when it can be changed. */
  keep?: Keeper;
  /** What a board reaches. Without it, only what is in its own file. */
  board?: BoardPlace;
  /** Where a board is edited together with others. */
  room?: FileRoom;
  /** What to do with a file that can't be shown. */
  share?: { label: string; onPress: () => void };
}) {
  // What it opened with. Saving gives the file new contents, and that is not a reason to open it again.
  const [{ name, shown, contents, pictures }] = useState(opening);
  const [open, setOpen] = useState<Open>();
  const [problem, setProblem] = useState<string>();
  const [slow, setSlow] = useState(false);
  const flush = keep?.flush;
  const fail = (error: unknown) =>
    setProblem(error instanceof Error ? error.message : "This file couldn't be opened.");

  useEffect(() => {
    if (shown === "none") return;
    let wanted = true;
    let office: OfficeFile | undefined;
    const timer = setTimeout(() => setSlow(true), 400);
    (async () => {
      const uri = await contents();
      // Decided before the file is opened to edit, so nothing can be saved over a PDF.
      const as = await shownAs(shown, uri);
      if (as === "docs" || as === "sheets" || as === "slides") {
        const made = await OfficeFile.open(as, uri, name);
        if (!wanted) return void made.close();
        office = made;
      }
      if (wanted) setOpen({ uri, as, office });
    })().catch((error: unknown) => wanted && fail(error));
    return () => {
      wanted = false;
      clearTimeout(timer);
      // The last change goes into the open file and is saved from it, so it closes after that.
      void Promise.resolve(flush?.())
        .then(() => office?.close())
        .catch(() => undefined);
    };
  }, [contents, flush, name, shown]);

  const navigation = useNavigation();
  // Another page can open the same file next, and has to find the last change in it.
  useEffect(() => navigation.addListener("blur", () => void flush?.()), [flush, navigation]);

  if (shown === "none")
    return <EmptyState title="Misty can't show this kind of file yet" action={share} />;
  if (problem) return <EmptyState title={problem} action={share} />;
  if (!open)
    return (
      <View className="flex-1 items-center justify-center">
        {slow ? <Spinner label="Opening" size="leading" /> : null}
      </View>
    );
  switch (open.as) {
    case "docs":
      return <DocViewer doc={open.office as OfficeFile<"docs">} keep={keep} />;
    case "sheets":
      return (
        <SheetViewer
          book={open.office as OfficeFile<"sheets">}
          plain={/\.[ct]sv$/i.test(name)}
          keep={keep}
        />
      );
    case "slides":
      return (
        <SlidesViewer
          deck={open.office as OfficeFile<"slides">}
          format={/\.(ppsx|potx)$/i.exec(name)?.[1]?.toLowerCase() ?? "pptx"}
          keep={keep}
        />
      );
    case "pdf":
      return <PdfViewer uri={open.uri} name={`pdf-${pictures}`} onProblem={fail} />;
    case "image":
      return <ImageViewer uri={open.uri} name={titleOf(name)} />;
    case "page":
    case "whiteboard":
      return (
        <BoardViewer
          board={board ?? { id: name, title: titleOf(name), library: () => [] }}
          room={room}
          uri={open.uri}
          kind={open.as}
          keep={keep}
          onProblem={fail}
        />
      );
    case "video":
      return <VideoViewer uri={open.uri} />;
    case "webm":
      return onAndroid ? (
        <VideoViewer uri={open.uri} />
      ) : (
        <WebmViewer uri={open.uri} onProblem={fail} />
      );
    default:
      return (
        <TextViewer
          uri={open.uri}
          markdown={open.as === "markdown"}
          prose={/\.(md|markdown|txt)$/i.test(name)}
          keep={keep}
          onProblem={fail}
        />
      );
  }
}
