import { Icon, NavRow, SectionHeading, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Search } from "lucide-react-native";
import type { PagesNavigation } from "@/shell/pages";
import { FileItem } from "./FileItem";
import type { PlaceFound } from "./use_files_found";

/** The person's own files in the search of the whole app, a few from each place. `go` closes the search first. */
export function FoundFiles({ found, words, go }: { found: readonly PlaceFound[]; words: string; go: (act: () => void) => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const shown = found.filter(({ files }) => files?.length);
  const silent = found.filter((item) => item.silent).map(({ place }) => place.name);
  if (!shown.length && !silent.length) return null;
  return (
    <>
      <SectionHeading title="Your files" />
      {shown.map(({ place, source, files, more }) => [
        ...files!.map((file) => (
          <FileItem
            key={`${place.id}\n${file.path}`}
            file={file}
            source={source}
            grid={false}
            where={place.name}
            onPress={() =>
              go(() =>
                file.folder
                  ? navigation.navigate("Place", { placeId: place.id, trail: [{ path: file.path, name: file.name }] })
                  : navigation.navigate("PlacedFile", { placeId: place.id, file, trail: [] }),
              )
            }
          />
        )),
        more ? (
          <NavRow
            key={place.id}
            mark={<Icon icon={Search} color="cream-muted" />}
            label={`Search all of ${place.name}`}
            onPress={() => go(() => navigation.navigate("Place", { placeId: place.id, find: words.trim() }))}
          />
        ) : null,
      ])}
      {silent.length ? <Text size="meta" tone="muted" className="px-4 py-1">{`Couldn't look in ${silent.join(", ")}.`}</Text> : null}
    </>
  );
}
