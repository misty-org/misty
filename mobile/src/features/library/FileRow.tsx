import { ChatRow, FileCard, FileKindMark, Icon, IconButton } from "@misty-ui/mobile";
import { Image } from "expo-image";
import { ChevronDown, ChevronRight, Lock } from "lucide-react-native";
import { StyleSheet, View } from "react-native";
import { changedAt, latest, versionCount } from "@/state/libraryStore";
import type { LibraryFile } from "@/state/libraryTypes";
import { useCover } from "./contents";
import { agoText, kindName, kindOf, titleOf } from "./kinds";
import { useNamed } from "./rights";

type Props = {
  file: LibraryFile;
  /** How many pages this person sees in it, for a notebook. */
  pages?: number;
  /** It is open beside the list. */ active?: boolean;
  onPress: () => void;
  onLongPress?: () => void;
};

const useSaver = (file: LibraryFile) =>
  useNamed(file.updatedBy ?? latest(file).savedBy)?.split(" ")[0] ?? "Someone";

const pagesText = (count: number) =>
  count ? `${count} ${count === 1 ? "note" : "notes"}` : "No notes yet";
const onlyYou = <Icon icon={Lock} size="detail" color="cream-muted" />;

export function FileRow({
  file,
  pages,
  inside,
  unfolded,
  onUnfold,
  ...press
}: Props & {
  /** It is listed under its notebook. */
  inside?: boolean;
  unfolded?: boolean;
  /** Shows or hides the pages in a notebook. */
  onUnfold?: () => void;
}) {
  const saver = useSaver(file);
  const row = (
    <ChatRow
      face={<FileKindMark bare={inside} kind={kindOf(file.name)} emoji={file.icon} />}
      name={titleOf(file.name)}
      line={
        inside
          ? undefined
          : pages === undefined
            ? `${kindName(file.name)}, ${versionCount(file) > 1 ? "changed" : "added"} by ${saver === "You" ? "you" : saver}`
            : pagesText(pages)
      }
      when={inside || onUnfold ? undefined : agoText(changedAt(file))}
      hint={file.open ? undefined : "only you"}
      end={file.open ? undefined : onlyYou}
      {...press}
    />
  );
  if (!onUnfold) return inside ? <View className="pl-9">{row}</View> : row;
  return (
    <View className="flex-row items-center">
      <View className="min-w-0 flex-1">{row}</View>
      <IconButton
        label={unfolded ? "Hide its notes" : "Show its notes"}
        icon={unfolded ? ChevronDown : ChevronRight}
        onPress={onUnfold}
      />
    </View>
  );
}

export function FileTile({ file, pages, className, ...press }: Props & { className?: string }) {
  const saver = useSaver(file);
  const cover = useCover(file);
  return (
    <FileCard
      kind={kindOf(file.name)}
      kindName={kindName(file.name)}
      name={titleOf(file.name)}
      emoji={file.icon}
      line={pages === undefined ? `${saver}, ${agoText(changedAt(file))}` : pagesText(pages)}
      end={file.open ? undefined : onlyYou}
      hint={file.open ? undefined : "only you"}
      cover={
        cover ? (
          <Image
            source={cover}
            contentFit="cover"
            contentPosition="top left"
            transition={160}
            style={StyleSheet.absoluteFill}
          />
        ) : undefined
      }
      className={className}
      {...press}
    />
  );
}
