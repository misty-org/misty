import type { WorkspaceContents } from "@misty/work/files/workspace_files";
import { nameOf } from "@misty/work/files/workspace_files";
import { EmptyState } from "@misty/ui-native";
import { useEffect, useState } from "react";
import { ActivityIndicator, View } from "react-native";
import { dropFile, passingFile } from "@/library/contents";
import { DocViewer } from "@/library/DocViewer";
import { shownWith, sizeText } from "@/library/kinds";
import { ImageViewer, VideoViewer } from "@/library/MediaViewer";
import { PdfViewer } from "@/library/PdfViewer";
import { SheetViewer } from "@/library/SheetViewer";
import { SlidesViewer } from "@/library/SlidesViewer";
import { OfficeFile } from "../../modules/office";

/** A file that isn't text, shown as the Library shows it. It is only read here. */
export function BinaryFile({ path, contents, computer }: { path: string; contents: WorkspaceContents; computer: string }) {
  const name = nameOf(path);
  const shown = /\.(svg|ico|bmp|avif)$/i.test(name) ? "image" : shownWith(name);
  const [open, setOpen] = useState<{ uri: string; office?: OfficeFile }>();
  const [problem, setProblem] = useState<string>();
  const fail = (reason: unknown) => setProblem(reason instanceof Error ? reason.message : "This file couldn't be opened.");
  const { data } = contents;
  useEffect(() => {
    if (!data) return;
    let wanted = true;
    let office: OfficeFile | undefined;
    const file = passingFile(name);
    (async () => {
      await file.write(data, { encoding: "base64" });
      if (shown === "docs" || shown === "sheets" || shown === "slides") {
        const made = await OfficeFile.open(shown, file.uri, name);
        if (!wanted) return void made.close();
        office = made;
      }
      if (wanted) setOpen({ uri: file.uri, office });
    })().catch((reason: unknown) => wanted && fail(reason));
    return () => {
      wanted = false;
      void office?.close().catch(() => undefined);
      dropFile(file.uri);
    };
  }, [data, name, shown]);
  if (problem) return <EmptyState title={problem} />;
  if (!data) return <EmptyState title={shown === "none" ? "Misty can’t show this kind of file" : `This file is ${sizeText(contents.size)}, too large to show here. Open it on ${computer}.`} />;
  if (!open) return <View className="flex-1 items-center justify-center"><ActivityIndicator accessibilityLabel="Opening" /></View>;
  switch (shown) {
    case "docs":
      return <DocViewer doc={open.office as OfficeFile<"docs">} />;
    case "sheets":
      return <SheetViewer book={open.office as OfficeFile<"sheets">} plain={false} />;
    case "slides":
      return <SlidesViewer deck={open.office as OfficeFile<"slides">} format="pptx" />;
    case "pdf":
      return <PdfViewer uri={open.uri} name={`pdf-${contents.changedAt}-${nameOf(open.uri)}`} onProblem={fail} />;
    case "image":
      return <ImageViewer uri={open.uri} name={name} />;
    case "video":
      return <VideoViewer uri={open.uri} />;
    default:
      return <EmptyState title="Misty can’t show this kind of file" />;
  }
}
