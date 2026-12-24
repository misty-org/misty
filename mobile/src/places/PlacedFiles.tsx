import { ActionBar, keyboardDismissMode, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import type { LucideIcon } from "lucide-react-native";
import { useMemo, useState, type ReactElement } from "react";
import { FlatList } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { PagesNavigation } from "@/shell/pages";
import { CopyRows } from "./CopyRows";
import { FileItem } from "./FileItem";
import { useFilePlaces } from "./file_places";
import { FileSheets, type FilesStep } from "./FileSheets";
import { countText } from "./file_words";
import { isStarred, keyFor, tagsOf, useKept, type KeptItem } from "./kept_items";
import type { OpenPlace, PhoneFile } from "./source";
import { openPlaced, useFileActs } from "./use_file_acts";

type Held = { at: OpenPlace; file: PhoneFile; step?: FilesStep };

/** Files from any of the places in one list, such as the starred ones. A file opens, and holding it shows its menu. */
export function PlacedFiles({
  items,
  grid = false,
  header,
  empty,
  picked,
  onPicked,
  away,
}: {
  items: readonly KeptItem[];
  grid?: boolean;
  header?: ReactElement;
  empty: ReactElement;
  /** Given while several are being picked, by `keyFor`. */
  picked?: ReadonlySet<string>;
  onPicked?: (picked: ReadonlySet<string>) => void;
  /** Takes the picked ones off this list. */
  away?: { label: string; icon: LucideIcon; act: (items: KeptItem[]) => void };
}) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { places, sourceOf } = useFilePlaces();
  const kept = useKept();
  const { act, clashSheet } = useFileActs();
  const [held, setHeld] = useState<Held>();
  const at = useMemo(() => new Map(places.map((place) => [place.id, { place, source: sourceOf(place) }])), [places, sourceOf]);
  const shown = useMemo(() => items.filter(({ placeId }) => at.has(placeId)), [at, items]);
  const lost = items.length - shown.length;
  const chosen = picked ? shown.filter((item) => picked.has(keyFor(item))) : [];
  return (
    <>
      <FlatList
        key={grid ? "grid" : "list"}
        data={shown}
        extraData={picked ?? kept}
        numColumns={grid ? 2 : 1}
        columnWrapperClassName={grid ? "px-2.5" : undefined}
        keyExtractor={keyFor}
        className="flex-1"
        contentContainerStyle={{ flexGrow: 1, paddingTop: 4.5, paddingBottom: bottom + 18 }}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode={keyboardDismissMode}
        ListHeaderComponent={header}
        ListEmptyComponent={lost ? undefined : empty}
        ListFooterComponent={
          lost ? <Text size="meta" tone="muted" className="px-4 py-2">{`${countText(lost)} ${lost === 1 ? "is" : "are"} in a place that isn't in Files right now.`}</Text> : undefined
        }
        renderItem={({ item }) => {
          const open = at.get(item.placeId)!;
          const { file } = item;
          const key = keyFor(item);
          return (
            <FileItem
              file={file}
              source={open.source}
              grid={grid}
              where={open.place.name}
              labels={tagsOf(kept, item.placeId, file.path)}
              starred={isStarred(kept, item.placeId, file.path)}
              selected={picked?.has(key)}
              onPress={() => {
                if (!picked) return openPlaced(navigation, open, file);
                const next = new Set(picked);
                if (!next.delete(key)) next.add(key);
                onPicked?.(next);
              }}
              onLongPress={picked ? undefined : () => setHeld({ at: open, file, step: "menu" })}
            />
          );
        }}
      />
      <CopyRows last={!chosen.length} />
      {chosen.length && away ? <ActionBar label="Selected files" actions={[{ label: away.label, icon: away.icon, onPress: () => away.act(chosen) }]} /> : null}
      {held ? (
        <FileSheets at={held.at} files={[held.file]} step={held.step} onStep={(step) => setHeld({ ...held, step })} onAct={(what) => act(held.at, what, [held.file])} />
      ) : null}
      {clashSheet}
    </>
  );
}
