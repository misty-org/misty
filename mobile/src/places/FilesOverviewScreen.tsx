import { Button, EmptyState, Icon, NavRow, PageHeader, SectionHeading, Spinner, TagDot, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { ArrowDownUp, CalendarDays, Clock, Images, MapPin, Star, Trash2, type LucideIcon } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { PagesNavigation } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { isComputer } from "./computer_source";
import { useCopies } from "./copy_list";
import { PlaceIcon } from "./FileItem";
import { useFilePlaces } from "./file_places";
import { allTags, useKept } from "./kept_items";
import type { OpenPlace } from "./source";
import { asProblem } from "./use_folder";

/** Everything about the person's files that isn't one place: what they opened, starred and put together, and every Trash. */
export function FilesOverviewScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const { places, sourceOf } = useFilePlaces();
  const { tagged } = useKept();
  const going = useCopies(({ copies }) => copies.filter(({ state }) => state !== "done").length);
  const all = places.map((place): OpenPlace => ({ place, source: sourceOf(place) }));
  const photos = all.find(({ source }) => source.located)?.place;
  const tags = allTags({ tagged });
  const bins = all.filter(({ source }) => source.trash);
  const computers = all.filter(({ source }) => isComputer(source));
  const row = (label: string, icon: LucideIcon, onPress: () => void, end?: string) => (
    <NavRow
      key={label}
      mark={<Icon icon={icon} color="cream-muted" />}
      label={label}
      hint={end}
      end={end ? <Text size="meta" tone="muted">{end}</Text> : undefined}
      onPress={onPress}
    />
  );
  if (!all.length)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Files" onBack={navigation.goBack} />
        <EmptyState title="No places yet" line="Add a folder, a storage account or a computer in Work." />
      </View>
    );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Files" onBack={navigation.goBack} />
      <ScrollView className="flex-1" contentContainerStyle={{ paddingTop: 9, paddingBottom: bottom + 18 }}>
        {row("Recent", Clock, () => navigation.navigate("FilesKept", { what: "recent" }))}
        {row("Starred", Star, () => navigation.navigate("FilesKept", { what: "starred" }))}
        {row("Albums", Images, () => navigation.navigate("FilesAlbums"))}
        {photos ? row("Photos by date", CalendarDays, () => navigation.navigate("FilesDates", { placeId: photos.id })) : null}
        {photos ? row("Map", MapPin, () => navigation.navigate("FilesMap", { placeId: photos.id })) : null}
        {row("Transfers", ArrowDownUp, () => navigation.navigate("FilesTransfers"), going ? going.toLocaleString() : undefined)}
        {tags.length ? <SectionHeading title="Tags" /> : null}
        {tags.map(({ name, color, count }) => (
          <NavRow
            key={name}
            mark={<TagDot color={color} />}
            label={name}
            end={<Text size="meta" tone="muted" className="tabular-nums">{count.toLocaleString()}</Text>}
            onPress={() => navigation.navigate("FilesKept", { what: "tag", key: name })}
          />
        ))}
        {bins.length ? <SectionHeading title="Trash" /> : null}
        {bins.map(({ place }) => (
          <NavRow key={place.id} mark={<Icon icon={Trash2} color="cream-muted" />} label={place.name} hint="Trash" onPress={() => navigation.navigate("FilesTrash", { placeId: place.id })} />
        ))}
        {computers.length ? <SectionHeading title={`This ${phoneWord}’s access`} /> : null}
        {computers.map((at) => (
          <Access key={at.place.id} at={at} onPress={() => navigation.navigate("Place", { placeId: at.place.id })} />
        ))}
        {computers.length ? (
          <Text size="meta" tone="muted" className="px-4 pt-1">
            Each computer decides which of your devices can open its files. To let this {phoneWord} in or keep it out, open Settings, Files on that computer.
          </Text>
        ) : null}
        <Text size="meta" tone="muted" className="px-4 pt-3">Recent files, stars, tags and albums stay on this {phoneWord}.</Text>
      </ScrollView>
    </View>
  );
}

/** Short words for how a computer answered. Anything else is said in its own. */
const answers: Record<string, string> = {
  files_off: "Files is off there",
  device_waiting: "Waits for your yes there",
  device_refused: "Not allowed",
  off: "Remote control is off",
  app_closed: "Misty is closed there",
  asleep: "Can't be reached",
  gone: "Can't be reached",
  two_factor_required: "Needs two-factor sign-in",
};

/**
 * Whether a computer lets this phone open its files. A computer that doesn't know this phone asks its person about it,
 * so it is only asked when the person here says so.
 */
function Access({ at: { place, source }, onPress }: { at: OpenPlace; onPress: () => void }) {
  const [said, setSaid] = useState<string>();
  const [asking, setAsking] = useState(false);
  if (!isComputer(source)) return null;
  const known = said ?? (source.isOpen() ? "Allowed" : undefined);
  const check = async () => {
    setAsking(true);
    try {
      await source.start();
      setSaid("Allowed");
    } catch (error) {
      const { code, message } = asProblem(error);
      setSaid(answers[code] ?? message);
    }
    setAsking(false);
  };
  return (
    <NavRow
      mark={<PlaceIcon place={place} />}
      label={place.name}
      hint={known}
      end={
        asking ? (
          <Spinner label={`Asking ${place.name}`} />
        ) : known ? (
          <Text size="meta" tone="muted" oneLine className="max-w-1/2">{known}</Text>
        ) : (
          <Button label="Check" accessibilityLabel={`Check ${place.name}`} variant="quiet" onPress={() => void check()} />
        )
      }
      onPress={onPress}
    />
  );
}
