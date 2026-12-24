import { EmptyState, FileKindMark, Icon, Meter, Notice, PageHeader, Press, Text } from "@misty/ui-native";
import type { SizePart } from "@misty/work/files/remote_tools";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { ChevronRight } from "lucide-react-native";
import { useCallback } from "react";
import { FlatList, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { bytesText, countText, markOf } from "./file_words";
import type { OpenPlace, PhoneFile } from "./source";
import { freeSpace } from "./tools/facts";
import { sizesIn } from "./tools/looking";
import { fileAt, folderAt } from "./tools/walk";
import { openPlaced } from "./use_file_acts";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** What takes up the room in a folder, the largest first. */
export function SizesScreen() {
  const { placeId, folder } = useRoute<RouteProp<Pages, "FilesSizes">>().params;
  return <WithPlace placeId={placeId} title="Folder sizes">{(at) => <Sizes at={at} folder={folder} />}</WithPlace>;
}

function Sizes({ at, folder }: { at: OpenPlace; folder: PhoneFile }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { source, place } = at;
  const look = useCallback(
    async (signal: AbortSignal, told: (words: string) => void) => {
      // What is left on the drive is good to know, but the sizes don't wait for it to work.
      const [parts, room] = await Promise.all([sizesIn(source, folder.path, signal, told), freeSpace(source, folder.path).catch(() => undefined)]);
      return { ...parts, room };
    },
    [folder.path, source],
  );
  const { answer, looking, problem, words, again, stop } = useLooking(look);
  const total = answer?.items.reduce((sum, item) => sum + item.bytes, 0) ?? 0;
  const open = (part: SizePart) => {
    if (part.folder) return navigation.push("FilesSizes", { placeId: place.id, folder: folderAt(part.path, part.name) });
    // A list of sizes doesn't say when it changed, which opening it needs.
    void fileAt(source, part.path).then((file) => navigation.isFocused() && openPlaced(navigation, at, file), () => navigation.isFocused() && again());
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={folder.name} line={answer ? `${bytesText(total)} in ${countText(answer.items.reduce((sum, item) => sum + item.items + 1, 0))}` : "Folder sizes"} onBack={navigation.goBack} />
      {!answer ? (
        <LookingState title="Adding up the sizes" looking={looking} words={words} problem={problem} onAgain={again} onStop={stop} />
      ) : (
        <FlatList
          data={answer.items}
          keyExtractor={({ path }) => path}
          className="flex-1"
          contentContainerStyle={{ flexGrow: 1, paddingBottom: bottom + 18 }}
          ListHeaderComponent={
            <>
              {answer.room?.total ? (
                <Meter className="px-4 py-3" label={`Drive on ${place.name}`} value={`${bytesText(answer.room.free)} free of ${bytesText(answer.room.total)}`} share={1 - answer.room.free / answer.room.total} />
              ) : null}
              {answer.cut ? <Notice className="mx-3 my-1" message="This folder holds more than fits here. These are the largest." /> : null}
            </>
          }
          ListEmptyComponent={<EmptyState title="Nothing takes any room here" />}
          renderItem={({ item }) => (
            <Press
              scrolls
              accessibilityLabel={[item.name, bytesText(item.bytes), item.folder ? countText(item.items) : ""].filter(Boolean).join(", ")}
              wash="rounded-lg bg-row-active"
              className="mx-2 min-h-12 flex-row items-center gap-3 rounded-lg px-2 py-1.5"
              onPress={() => open(item)}
            >
              <FileKindMark kind={markOf({ ...item, size: item.bytes, modifiedAt: 0 })} />
              <View className="min-w-0 flex-1 gap-1">
                <View className="flex-row items-baseline gap-2">
                  <Text oneLine weight="medium" className="min-w-0 flex-1">{item.name}</Text>
                  <Text size="meta" tone="muted" className="tabular-nums">{bytesText(item.bytes)}</Text>
                </View>
                <View className="h-1.5 overflow-hidden rounded-full bg-control-hover">
                  <View style={{ width: `${total ? (100 * item.bytes) / total : 0}%` }} className="h-full rounded-full bg-cream-muted" />
                </View>
              </View>
              {item.folder ? <Icon icon={ChevronRight} size="detail" color="cream-muted" /> : null}
            </Press>
          )}
        />
      )}
    </View>
  );
}
