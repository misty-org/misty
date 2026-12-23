import { useMemo } from "react";
import { computerSource, type ComputerSource } from "./computer_source";
import { useFiles } from "./files_store";
import { usePhonePlaces } from "./phone";
import { sampleCarrier, sampleComputers } from "./sample";
import { computerPlaceId, type FilePlace, type FileSource } from "./source";

// Computers are kept once, so a file that is open knows what it was when its contents were brought.
const sources = new Map<string, ComputerSource>(sampleComputers.map((computer) => [computer.id, computerSource(computer, sampleCarrier)]));
const computers: FilePlace[] = sampleComputers.map(({ id, name }) => ({ id: computerPlaceId(id), kind: "computer", name, root: "", computerId: id }));

/** Forgets what the computers said, such as their folders and what was opened from them. */
export const forgetSources = () => sources.forEach((source) => source.forget());

/** Every place Files opens: the person's computers, then what is on this phone. */
export function useFilePlaces() {
  const phone = usePhonePlaces();
  const { places: onPhone, sourceOf: phoneSource, askForPhotos, choosePhotos } = phone;
  return useMemo(
    () => ({
      ...phone,
      // Other photos can be seen afterwards, so what shows them reads again.
      askForPhotos: () => askForPhotos().finally(() => useFiles.getState().changed("photos")),
      choosePhotos: () => choosePhotos().finally(() => useFiles.getState().changed("photos")),
      places: [...computers, ...onPhone],
      sourceOf: (place: FilePlace): FileSource => (place.computerId && sources.get(place.computerId)) || phoneSource(place),
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [onPhone, phone.photos],
  );
}

/** One place by its ID, and what can be done in it. Nothing when it was taken away. */
export function usePlaceAt(id: string) {
  const { places, sourceOf } = useFilePlaces();
  const place = places.find((item) => item.id === id);
  const source = useMemo(
    () => place && sourceOf(place),
    // The same place keeps its source, so its pages don't read again whenever the list is made anew.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [place?.id, place?.root],
  );
  return place && source ? { place, source } : undefined;
}
