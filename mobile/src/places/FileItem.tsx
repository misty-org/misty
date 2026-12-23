import { CheckMark, ChatRow, FileCard, FileKindMark, Icon, TagDots, type ThemeColor } from "@misty/ui-native";
import { Image } from "expo-image";
import { ChevronRight, HardDrive, Images, Laptop, Smartphone, FolderOpen, type LucideIcon } from "lucide-react-native";
import { memo, useEffect, useState } from "react";
import { StyleSheet } from "react-native";
import { agoText } from "@/library/kinds";
import { bytesText, kindWord, markOf } from "./file_words";
import type { FilePlace, FileSource, PhoneFile } from "./source";

const placeIcons: Record<FilePlace["kind"], LucideIcon> = { computer: Laptop, misty: Smartphone, picked: FolderOpen, photos: Images };

export const PlaceIcon = ({ place, color = "cream-muted" }: { place: FilePlace; color?: ThemeColor }) => <Icon icon={placeIcons[place.kind]} color={color} />;
export const DriveIcon = () => <Icon icon={HardDrive} color="cream-muted" />;

/** Wide enough for a card on every phone, and asked for once for both the row and the card. */
const pictureSize = 360;

function useThumbnail(source: FileSource, file: PhoneFile) {
  const key = `${file.path}\n${file.modifiedAt}`;
  const [found, setFound] = useState<{ key: string; uri?: string }>();
  useEffect(() => {
    if (file.folder || !source.thumbnail) return;
    let wanted = true;
    source.thumbnail(file, pictureSize).then((uri) => wanted && setFound({ key, uri })).catch(() => undefined);
    return () => {
      wanted = false;
    };
    // The key says which contents these are.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, source]);
  return found?.key === key ? found.uri : undefined;
}

export type FileItemProps = {
  file: PhoneFile;
  source: FileSource;
  grid: boolean;
  /** Where it is, for a file that search found. */
  where?: string;
  /** Given while several are being picked. */
  selected?: boolean;
  onPress: (file: PhoneFile) => void;
  onLongPress?: (file: PhoneFile) => void;
};

/** A file or a folder in a list, as a row or as a card with its picture. */
export const FileItem = memo(function FileItem({ file, source, grid, where, selected, onPress, onLongPress }: FileItemProps) {
  const uri = useThumbnail(source, file);
  const picture = uri ? <Image source={uri} recyclingKey={uri} contentFit="cover" transition={160} style={StyleSheet.absoluteFill} /> : undefined;
  const when = file.modifiedAt > 0 ? agoText(file.modifiedAt) : "";
  const press = { onPress: () => onPress(file), onLongPress: onLongPress && (() => onLongPress(file)) };
  const tags = file.tags?.length ? <TagDots tags={file.tags} /> : null;
  const hint = file.tags?.length ? `tags: ${file.tags.map((tag) => tag.name).join(", ")}` : undefined;
  if (grid)
    return (
      <FileCard
        kind={markOf(file)}
        kindName={kindWord(file)}
        name={file.name}
        line={where ?? when}
        cover={picture}
        end={tags}
        hint={hint}
        selected={selected}
        className="w-1/2"
        {...press}
      />
    );
  const about = file.folder ? "Folder" : [kindWord(file), file.size ? bytesText(file.size) : ""].filter(Boolean).join(", ");
  return (
    <ChatRow
      face={<FileKindMark kind={markOf(file)} picture={picture} />}
      name={file.name}
      line={where ? `${about}, in ${where}` : about}
      when={when}
      hint={hint}
      end={
        <>
          {tags}
          {selected === undefined ? file.folder ? <Icon icon={ChevronRight} size="detail" color="cream-muted" /> : null : <CheckMark checked={selected} />}
        </>
      }
      accessibilityRole={selected === undefined ? "button" : "checkbox"}
      accessibilityState={selected === undefined ? undefined : { checked: selected }}
      {...press}
    />
  );
});
