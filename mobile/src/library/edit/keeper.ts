import { File } from "expo-file-system";
import { useEffect, useMemo, useRef } from "react";
import { AppState } from "react-native";
import { latest, useLibrary } from "@/model/library_store";
import { keptFile } from "../contents";

/** Writes the contents to an address, and says how large they are. */
export type Write = (uri: string) => Promise<number>;

export type Keeper = {
  /** Saves soon. Many changes in a row are saved once. */
  changed: (write: Write) => void;
  /** Counts work that is still on its way into the file, so the file isn't saved or closed before it. */
  hold: <Work extends Promise<unknown>>(work: Work) => Work;
  /** Saves now, once nothing is on its way any more. */
  flush: () => Promise<void>;
};

/** How long after the last change a file is saved. */
const soon = 700;

/** Saves a file as it is edited. One sitting makes one version, however many changes it holds. */
export function useKeeper(id: string, name: string, onSaved?: (version: number, uri: string) => void, onProblem?: (problem?: string) => void): Keeper {
  const told = useRef({ onSaved, onProblem });
  useEffect(() => {
    told.current = { onSaved, onProblem };
  });
  const keeper = useMemo<Keeper>(() => {
    let waiting: Write | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let kept: { version: number; uri: string } | undefined;
    let line = Promise.resolve();
    const held = new Set<Promise<unknown>>();
    const save = async () => {
      clearTimeout(timer);
      const write = waiting;
      waiting = undefined;
      const { files, save: keep } = useLibrary.getState();
      const file = files.find((item) => item.id === id);
      if (!write || !file) return;
      const to = keptFile(name);
      try {
        const size = await write(to.uri);
        const version = kept?.version ?? latest(file).version + 1;
        // The page hears of it first, so it knows the new version is the one it already shows.
        told.current.onSaved?.(version, to.uri);
        keep(id, to.uri, size, version);
        const before = kept;
        kept = { version, uri: to.uri };
        if (before) new File(before.uri).delete();
        told.current.onProblem?.(undefined);
      } catch (error) {
        waiting ??= write;
        told.current.onProblem?.(`Not saved. ${error instanceof Error ? error.message : "Try again."}`);
      }
    };
    const settle = async () => {
      while (held.size) await Promise.allSettled(held);
    };
    return {
      flush: () => (line = line.then(settle).then(save)),
      hold(work) {
        held.add(work);
        const done = () => void held.delete(work);
        work.then(done, done);
        return work;
      },
      changed(write) {
        waiting = write;
        clearTimeout(timer);
        timer = setTimeout(() => void (line = line.then(save)), soon);
      },
    };
  }, [id, name]);
  useEffect(() => {
    const leaving = AppState.addEventListener("change", (state) => state !== "active" && void keeper.flush());
    return () => leaving.remove();
  }, [keeper]);
  return keeper;
}
