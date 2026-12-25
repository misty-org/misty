import { CheckMark, ChatRow, FileCard, FileKindMark, Icon, TagDots, type ThemeColor } from "@misty/ui-native";
import { Image } from "expo-image";
import { ChevronRight, Cloud, HardDrive, Images, Laptop, Smartphone, FolderOpen, Star, Tablet, type LucideIcon } from "lucide-react-native";
import { memo, useEffect, useState } from "react";
import { StyleSheet, View } from "react-native";
import { agoText } from "@/library/kinds";
import { onPad } from "@/shell/this_phone";
import { bytesText, kindWord, markOf } from "./file_words";
import type { Tag } from "./kept_items";
import type { FilePlace, FileSource, PhoneFile } from "./source";

const placeIcons: Record<FilePlace["kind"], LucideIcon> = { computer: Laptop, misty: onPad ? Tablet : Smartphone, picked: FolderOpen, photos: Images, storage: Cloud };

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
  /** The labels it was given on this phone. */
  labels?: readonly Tag[];
  starred?: boolean;
  /** Given while several are being picked. */
  selected?: boolean;
  onPress: (file: PhoneFile) => void;
  onLongPress?: (file: PhoneFile) => void;
};

/** A file or a folder in a list, as a row or as a card with its picture. */
export const FileItem = memo(function FileItem({ file, source, grid, where, labels, starred, selected, onPress, onLongPress }: FileItemProps) {
  const uri = useThumbnail(source, file);
  const picture = uri ? <Image source={uri} recyclingKey={uri} contentFit="cover" transition={160} style={StyleSheet.absoluteFill} /> : undefined;
  const when = file.modifiedAt > 0 ? agoText(file.modifiedAt) : "";
  const press = { onPress: () => onPress(file), onLongPress: onLongPress && (() => onLongPress(file)) };
  const all = [...(file.tags ?? []), ...(labels ?? [])];
  const marks =
    all.length || starred ? (
      <View className="flex-row items-center gap-1.5">
        {starred ? <Icon icon={Star} size="detail" color="tone-amber" /> : null}
        <TagDots tags={all} />
      </View>
    ) : null;
  const hint = [starred ? "starred" : "", all.length ? `tags: ${all.map((tag) => tag.name).join(", ")}` : ""].filter(Boolean).join(", ") || undefined;
  if (grid)
    return (
      <FileCard
        kind={markOf(file)}
        kindName={kindWord(file)}
        name={file.name}
        line={where ?? when}
        cover={picture}
        end={marks}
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
          {marks}
          {selected === undefined ? file.folder ? <Icon icon={ChevronRight} size="detail" color="cream-muted" /> : null : <CheckMark checked={selected} />}
        </>
      }
      accessibilityRole={selected === undefined ? "button" : "checkbox"}
      accessibilityState={selected === undefined ? undefined : { checked: selected }}
      {...press}
    />
  );
});
