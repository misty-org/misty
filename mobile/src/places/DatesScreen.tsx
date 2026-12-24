import { EmptyState, Icon, NavRow, Notice, PageHeader, SectionHeading, Text } from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { CalendarDays } from "lucide-react-native";
import { useMemo } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { countText } from "./file_words";
import { useFilePlaces } from "./file_places";
import { FolderProblem, FolderReading, photosClosed, SomePhotos } from "./FolderState";
import type { KeptItem } from "./kept_items";
import { everything } from "./phone/photo_source";
import { PlacedFiles } from "./PlacedFiles";
import type { OpenPlace, PhoneFile } from "./source";
import { useFolder } from "./use_folder";
import { WithPlace } from "./WithPlace";

/** The photos by when they were taken: the months first, and then those of one month. */
export function DatesScreen() {
  const { placeId, month } = useRoute<RouteProp<Pages, "FilesDates">>().params;
  return <WithPlace placeId={placeId} title="By date">{(at) => <Dates at={at} month={month} />}</WithPlace>;
}

/** "2026-12", or nothing for a photo that doesn't say when it was taken. */
const monthOf = ({ modifiedAt }: PhoneFile) => {
  if (modifiedAt <= 0) return "";
  const at = new Date(modifiedAt);
  return `${at.getFullYear()}-${String(at.getMonth() + 1).padStart(2, "0")}`;
};
const nameOf = (month: string, year: boolean) => {
  if (!month) return "No date";
  const [at, number] = month.split("-").map(Number);
  return new Date(at!, number! - 1, 1).toLocaleString(undefined, { month: "long", ...(year ? { year: "numeric" } : {}) });
};

function Dates({ at: { place, source }, month }: { at: OpenPlace; month?: string }) {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { photos, askForPhotos, choosePhotos } = useFilePlaces();
  const { files, problem, coming, again } = useFolder(place, source, everything);
  const months = useMemo(() => {
    const found = new Map<string, PhoneFile[]>();
    for (const file of files ?? []) {
      const key = monthOf(file);
      const held = found.get(key);
      if (held) held.push(file);
      else found.set(key, [file]);
    }
    return found;
  }, [files]);
  const items = useMemo((): KeptItem[] => (month === undefined ? [] : (months.get(month) ?? [])).map((file) => ({ placeId: place.id, file })), [month, months, place.id]);
  const closed = photosClosed(place, photos, () => void askForPhotos().catch(() => undefined));
  // The newest first. Those with no date come last.
  const keys = [...months.keys()].sort((a, b) => (a < b ? 1 : a > b ? -1 : 0));
  const title = month === undefined ? "By date" : nameOf(month, true);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={title} line={month !== undefined && items.length ? countText(items.length) : place.name} onBack={navigation.goBack} />
      {closed ??
        (!files ? (
          problem ? <FolderProblem problem={problem} onAgain={() => void again()} /> : <FolderReading name={place.name} />
        ) : month !== undefined ? (
          <PlacedFiles grid items={items} empty={<EmptyState title="No photos in this month any more" />} />
        ) : (
          <ScrollView className="flex-1" contentContainerStyle={{ flexGrow: 1, paddingBottom: bottom + 18 }}>
            <SomePhotos place={place} photos={photos} onChoose={() => void choosePhotos().catch(() => undefined)} />
            {problem ? <Notice className="mx-3 mt-2" tone="error" message={problem.message} action={{ label: "Try again", onPress: () => void again() }} /> : null}
            {keys.length ? null : <EmptyState title="No photos here" />}
            {keys.map((key, index) => {
              const year = key.slice(0, 4);
              const count = months.get(key)!.length;
              return [
                key && year !== keys[index - 1]?.slice(0, 4) ? <SectionHeading key={year} title={year} /> : null,
                <NavRow
                  key={key || "none"}
                  mark={<Icon icon={CalendarDays} color="cream-muted" />}
                  label={nameOf(key, false)}
                  hint={countText(count)}
                  end={<Text size="meta" tone="muted" className="tabular-nums">{count.toLocaleString()}</Text>}
                  onPress={() => navigation.push("FilesDates", { placeId: place.id, month: key })}
                />,
              ];
            })}
            {coming ? <Text size="meta" tone="muted" className="px-4 py-2">Reading the older ones</Text> : null}
          </ScrollView>
        ))}
    </View>
  );
}
