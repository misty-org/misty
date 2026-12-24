import { Button, EmptyState, PageHeader, SectionHeading } from "@misty/ui-native";
import { useNavigation, useRoute, type RouteProp } from "@react-navigation/native";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Linking, useColorScheme, View } from "react-native";
import type { Pages, PagesNavigation } from "@/shell/pages";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/shell/PackedPage";
import page from "../../assets/map/map.html";
import type { MapPage, MapSpot, MapTold } from "../../../packages/map/src/bridge";
import { useFilePlaces } from "./file_places";
import { countText } from "./file_words";
import { photosClosed } from "./FolderState";
import type { KeptItem } from "./kept_items";
import { PlacedFiles } from "./PlacedFiles";
import type { FileSource, OpenPlace } from "./source";
import { LookingState, useLooking } from "./use_looking";
import { WithPlace } from "./WithPlace";

/** Where photos were taken. The same photos are listed under the map, so nobody needs the map to reach one. */
export function MapScreen() {
  const { placeId } = useRoute<RouteProp<Pages, "FilesMap">>().params;
  return <WithPlace placeId={placeId} title="Map">{(at) => (at.source.located ? <Located at={at} located={at.source.located} /> : null)}</WithPlace>;
}

function Located({ at: { place }, located }: { at: OpenPlace; located: NonNullable<FileSource["located"]> }) {
  const navigation = useNavigation<PagesNavigation>();
  const { photos, askForPhotos } = useFilePlaces();
  const allowed = photos === "all" || photos === "some";
  const look = useCallback(
    async (signal: AbortSignal, told: (words: string) => void) =>
      allowed ? located((done, total) => told(`Looked at ${done.toLocaleString()} of ${countText(total, "photo")}`), signal) : [],
    [allowed, located],
  );
  const { answer, looking, problem, words, again, stop } = useLooking(look);
  const [chosen, setChosen] = useState<ReadonlySet<string>>();
  const items = useMemo((): KeptItem[] => (answer ?? []).filter(({ file }) => !chosen || chosen.has(file.path)).map(({ file }) => ({ placeId: place.id, file })), [answer, chosen, place.id]);
  const spots = useMemo((): MapSpot[] => (answer ?? []).map(({ file, latitude, longitude }) => ({ id: file.path, latitude, longitude })), [answer]);
  const closed = photosClosed(place, photos, () => void askForPhotos().catch(() => undefined));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Map" line={place.name} onBack={navigation.goBack} />
      {closed ??
        (!answer ? (
          <LookingState title="Looking for where photos were taken" looking={looking} words={words} problem={problem} onAgain={again} onStop={stop} />
        ) : !answer.length ? (
          <EmptyState title="No photo here says where it was taken" />
        ) : (
          <>
            <PhotoMap spots={spots} onChosen={(ids) => setChosen(new Set(ids))} />
            <View className="flex-1 border-t-[0.5px] border-charcoal-border">
              <SectionHeading title={chosen ? "Taken here" : "All with a place"} count={items.length} end={chosen ? <Button label="Show all" variant="quiet" onPress={() => setChosen(undefined)} /> : undefined} />
              <PlacedFiles grid items={items} empty={<EmptyState title="These photos are gone" />} />
            </View>
          </>
        ))}
    </View>
  );
}

const run = (page: PackedPageHandle | null, what: keyof MapPage, ...values: unknown[]) => page?.run(what, ...values);

/** The map itself, drawn by the desktop's own map on a page packed into the app. It is told where, and never which photo. */
function PhotoMap({ spots, onChosen }: { spots: MapSpot[]; onChosen: (ids: string[]) => void }) {
  const dark = useColorScheme() !== "light";
  const colors = useAppColors();
  const web = useRef<PackedPageHandle>(null);
  const [ready, setReady] = useState(false);
  const [opened, setOpened] = useState(false);
  const [failed, setFailed] = useState(false);
  const [tries, setTries] = useState(0);
  useEffect(() => {
    if (ready) run(web.current, "open", { dark, colors });
  }, [colors, dark, ready]);
  useEffect(() => {
    if (ready) run(web.current, "show", spots);
  }, [ready, spots]);
  return (
    <View className="flex-1">
      <PackedPage<MapTold>
        // Trying again starts the page anew, since it may never have opened.
        key={tries}
        ref={web}
        page={page}
        shown={opened || failed}
        onHear={(told) => {
          switch (told.type) {
            case "ready":
              return setReady(true);
            case "opened":
              setFailed(false);
              return setOpened(true);
            case "failed":
              return setFailed(true);
            case "chosen":
              return onChosen(told.ids);
            case "link":
              // Only the credit of the map service is a link.
              return void (told.url.startsWith("https://") && Linking.openURL(told.url));
          }
        }}
        onEnded={() => {
          setReady(false);
          setOpened(false);
        }}
        onProblem={() => setFailed(true)}
      />
      {failed ? (
        <View className="absolute inset-0 bg-charcoal-bg">
          <EmptyState
            title="The map couldn't open"
            line="It needs to reach the map service. Check the connection."
            action={{
              label: "Try again",
              onPress: () => {
                setFailed(false);
                setReady(false);
                setOpened(false);
                setTries(tries + 1);
              },
            }}
          />
        </View>
      ) : null}
    </View>
  );
}
