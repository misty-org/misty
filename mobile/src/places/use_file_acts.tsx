import { useNavigation } from "@react-navigation/native";
import type { PagesNavigation } from "@/shell/pages";
import { useClashes } from "./ClashSheet";
import { startCopy, startDuplicate } from "./copies";
import type { FarAct } from "./FileSheets";
import { useFilePlaces } from "./file_places";
import type { Step } from "./file_words";
import type { OpenPlace, PhoneFile } from "./source";
import { opensArchive, startExtract, startZip } from "./tools/archives";

/** Opens a folder, an archive or a file on its own page. `trail` is the way to the folder it is in. */
export function openPlaced(navigation: PagesNavigation, { place, source }: OpenPlace, file: PhoneFile, trail: readonly Step[] = []) {
  if (file.folder) navigation.push("Place", { placeId: place.id, trail: [...trail, { path: file.path, name: file.name }] });
  else if (opensArchive(source, file)) navigation.push("FilesArchive", { placeId: place.id, file });
  else navigation.push("PlacedFile", { placeId: place.id, file, trail: [...trail] });
}

type More = { trail?: readonly Step[]; /** A moved file isn't there any more, so its own page gives way to the question. */ gives?: boolean };

/** What goes on outside the sheets of a file, the same from every page that lists some. */
export function useFileActs() {
  const navigation = useNavigation<PagesNavigation>();
  const { places, sourceOf } = useFilePlaces();
  const { askThen, clashSheet } = useClashes();
  const misty = places.find((item) => item.kind === "misty");
  const act = (at: OpenPlace, what: FarAct, some: readonly PhoneFile[], { trail, gives }: More = {}) => {
    const files = [...some];
    const [file, second] = files;
    if (!file) return;
    const placeId = at.place.id;
    const pick = (how: "copy" | "move" | "merge" | "compare") => navigation.navigate("PickFolder", { placeId, files, how });
    switch (what) {
      case "open":
        return openPlaced(navigation, at, file, trail);
      case "copy":
        return pick("copy");
      case "move":
        return gives ? navigation.replace("PickFolder", { placeId, files, how: "move" }) : pick("move");
      case "save": {
        if (!misty) return;
        const to = { place: misty, source: sourceOf(misty) };
        return void askThen(files, to, misty.root, misty.name, (goes) => startCopy(at, goes.files, to, misty.root, misty.name, "copy", goes.over));
      }
      case "duplicate":
        return startDuplicate(at, files);
      case "extract":
        return startExtract(at, file);
      case "zip":
        return startZip(at, files);
      case "renameMany":
        return navigation.navigate("FilesRename", { placeId, files });
      case "compare":
        return second && navigation.navigate("FilesCompare", { left: { placeId, file }, right: { placeId, file: second } });
      case "compareWith":
        return pick("compare");
      case "mergeInto":
        return pick("merge");
      case "versions":
        return navigation.navigate("FilesVersions", { placeId, file });
      case "sizes":
        return navigation.navigate("FilesSizes", { placeId, folder: file });
      case "duplicates":
        return navigation.navigate("FilesDuplicates", { placeId, folder: file });
      case "arrange":
        return navigation.navigate("FilesArrange", { placeId, folder: file });
    }
  };
  return { act, clashSheet };
}
