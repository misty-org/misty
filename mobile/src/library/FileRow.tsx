import { ChatRow, FileCard, FileKindMark } from "@misty/ui-native";
import { Image } from "expo-image";
import { StyleSheet } from "react-native";
import { me, useChats } from "@/model/chat_store";
import { latest } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import { useCover } from "./contents";
import { agoText, kindName, kindOf, titleOf } from "./kinds";

type Props = { file: LibraryFile; onPress: () => void; onLongPress?: () => void };

function useSaver(file: LibraryFile) {
  const id = latest(file).savedBy;
  const name = useChats((state) => state.people.find((person) => person.id === id)?.name);
  return id === me ? "You" : (name?.split(" ")[0] ?? "Someone");
}

export function FileRow({ file, ...press }: Props) {
  const saver = useSaver(file);
  return (
    <ChatRow
      face={<FileKindMark kind={kindOf(file.name)} />}
      name={titleOf(file.name)}
      line={`${kindName(file.name)}, ${file.versions.length > 1 ? "changed" : "added"} by ${saver === "You" ? "you" : saver}`}
      when={agoText(latest(file).at)}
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
      line={`${saver}, ${agoText(latest(file).at)}`}
      cover={cover ? <Image source={cover} contentFit="cover" contentPosition="top left" transition={160} style={StyleSheet.absoluteFill} /> : undefined}
      className={className}
      {...press}
    />
  );
}
