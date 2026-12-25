import { ChatRow, FileCard, FileKindMark } from "@misty/ui-native";
import { Image } from "expo-image";
import { StyleSheet } from "react-native";
import { changedAt, latest, versionCount } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import { useCover } from "./contents";
import { agoText, kindName, kindOf, titleOf } from "./kinds";
import { useNamed } from "./rights";

type Props = { file: LibraryFile; /** It is open beside the list. */ active?: boolean; onPress: () => void; onLongPress?: () => void };

const useSaver = (file: LibraryFile) => useNamed(file.updatedBy ?? latest(file).savedBy)?.split(" ")[0] ?? "Someone";

export function FileRow({ file, ...press }: Props) {
  const saver = useSaver(file);
  return (
    <ChatRow
      face={<FileKindMark kind={kindOf(file.name)} />}
      name={titleOf(file.name)}
      line={`${kindName(file.name)}, ${versionCount(file) > 1 ? "changed" : "added"} by ${saver === "You" ? "you" : saver}`}
      when={agoText(changedAt(file))}
      {...press}
    />
  );
}

export function FileTile({ file, className, ...press }: Props & { className?: string }) {
  const saver = useSaver(file);
  const cover = useCover(file);
  return (
    <FileCard
      kind={kindOf(file.name)}
      kindName={kindName(file.name)}
      name={titleOf(file.name)}
      line={`${saver}, ${agoText(changedAt(file))}`}
      cover={cover ? <Image source={cover} contentFit="cover" contentPosition="top left" transition={160} style={StyleSheet.absoluteFill} /> : undefined}
      className={className}
      {...press}
    />
  );
}
