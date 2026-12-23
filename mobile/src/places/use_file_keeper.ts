import { useEffect, useMemo, useRef, useState } from "react";
import { AppState } from "react-native";
import { listKeeper, makeFileKeeper, type FileKeeper, type Told } from "./file_keeper";
import { folderOf, type Step } from "./file_words";
import type { FilePlace, FileSource, PhoneFile } from "./source";

/** Saves one file for as long as its page is open, and before Misty leaves the screen. */
export function useFileKeeper(place: FilePlace, source: FileSource, file: PhoneFile, trail: readonly Step[], told: Told): FileKeeper {
  const latest = useRef(told);
  useEffect(() => {
    latest.current = told;
  });
  const left = useRef(false);
  const [first] = useState(() => ({ place, source, file, folder: folderOf(place, file, trail) }));
  const keeper = useMemo(() => makeFileKeeper(first, () => latest.current, () => left.current), [first]);
  useEffect(() => {
    const leaving = AppState.addEventListener("change", (state) => state !== "active" && void keeper.flush());
    return () => leaving.remove();
  }, [keeper]);
  useEffect(() => {
    left.current = false;
    const unlist = listKeeper(place.id, keeper);
    return () => {
      left.current = true;
      // It stays listed until its last change is settled, so signing out in the meantime still finds it.
      void keeper.flush().finally(() => left.current && !keeper.behind() && unlist());
    };
  }, [keeper, place.id]);
  return keeper;
}
