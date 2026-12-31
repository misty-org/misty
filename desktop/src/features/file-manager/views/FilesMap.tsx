import { useEffect, useMemo, useState } from "react";
import { PhotoMap } from "@misty-ui/desktop";
import { albumsAPI, onFilesEvent, sourcesEvent, type LocatedItem } from "@/features/file-access";
import { shownItem } from "@/features/file-manager/model";

const OPENFREEMAP = {
  light: "https://tiles.openfreemap.org/styles/positron",
  dark: "https://tiles.openfreemap.org/styles/dark",
};

export function FilesMap({ onChosen }: { onChosen(ids: ReadonlySet<string> | null): void }) {
  const [located, setLocated] = useState<LocatedItem[]>([]);
  useEffect(() => {
    let live = true;
    const load = () =>
      void albumsAPI.located().then(
        (found) => live && setLocated(found),
        () => undefined,
      );
    load();
    const stop = onFilesEvent(sourcesEvent, load);
    return () => {
      live = false;
      stop();
    };
  }, []);
  const points = useMemo(
    () =>
      located.map((found) => ({
        id: shownItem(found.item).id,
        latitude: found.latitude,
        longitude: found.longitude,
      })),
    [located],
  );
  return (
    <PhotoMap
      label="Where your pictures and videos were taken"
      points={points}
      styles={OPENFREEMAP}
      onSelect={(ids) => onChosen(ids.length ? new Set(ids) : null)}
    />
  );
}
