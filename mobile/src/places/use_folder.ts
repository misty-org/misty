import { useIsFocused } from "@react-navigation/native";
import { useCallback, useEffect, useRef, useState } from "react";
import { AppState } from "react-native";
import { useFiles, useView } from "./files_store";
import { forgetFolders, knownFolder, rememberFolder } from "./known_folders";
import { FilesProblem, type FilePlace, type FileSource, type Listed } from "./source";

type Read = { files?: Listed; problem?: FilesProblem; at: number; /** The rest of `files` is on its way. */ coming?: boolean };

/** A folder seen again after this long is read again. */
const stale = 20_000;

/** How many seconds to wait before a computer that waits for a yes is asked again. The last one repeats. */
const pauses = [3, 5, 10, 20, 30, 60];

/** After these a computer no longer lets its files be seen, so the last list goes too. */
const closing = new Set(["off", "files_off", "device_waiting", "device_refused", "two_factor_required"]);

export const asProblem = (error: unknown) =>
  error instanceof FilesProblem ? error : new FilesProblem("failed", (error instanceof Error && error.message) || "Something went wrong. Try again.");

function useActive() {
  const [active, setActive] = useState(() => AppState.currentState !== "background");
  useEffect(() => {
    const change = AppState.addEventListener("change", (state) => setActive(state === "active"));
    return () => change.remove();
  }, []);
  return active;
}

/**
 * What a folder holds. It is read when it is opened, seen again, changed from this phone or pulled down. A computer
 * that waits for a yes is asked again by itself, for as long as the page is on screen.
 */
export function useFolder(place: FilePlace, source: FileSource, path: string) {
  const placeId = place.id;
  const { hidden } = useView(place);
  const [read, setRead] = useState<Read>(() => ({ files: knownFolder(placeId, path, hidden), at: 0 }));
  const [reading, setReading] = useState(true);
  const [pulled, setPulled] = useState(false);
  const changes = useFiles((state) => state.changes[placeId] ?? 0);
  const focused = useIsFocused();
  const now = useRef<AbortController>(undefined);

  const again = useCallback(
    async (byHand = false) => {
      now.current?.abort();
      const turn = new AbortController();
      now.current = turn;
      setReading(true);
      setPulled(byHand);
      try {
        // What is shown never gets shorter while the rest is still coming.
        const arrived = (files: Listed) =>
          !turn.signal.aborted && setRead((last) => (last.files && last.files.length >= files.length ? last : { files, at: last.at, coming: true }));
        const files = await source.list(path, turn.signal, { arrived, hidden });
        if (turn.signal.aborted) return;
        rememberFolder(placeId, path, hidden, files);
        setRead({ files, at: Date.now() });
      } catch (error) {
        if (turn.signal.aborted) return;
        const problem = asProblem(error);
        const kept = !closing.has(problem.code);
        // The computer closed all of its folders, not only this one.
        if (!kept) forgetFolders((id) => id === placeId);
        setRead((last) => ({ files: kept ? last.files : undefined, at: last.at, problem }));
      }
      setReading(false);
      setPulled(false);
    },
    [hidden, path, placeId, source],
  );

  /** The change and the choice about hidden files that were last read for. */
  const seen = useRef("");
  const last = useRef(read);
  useEffect(() => {
    last.current = read;
  });
  useEffect(() => {
    if (!focused) return;
    const look = () => {
      const { at, problem } = last.current;
      const wanted = `${changes} ${hidden}`;
      if (seen.current === wanted && !problem && Date.now() - at < stale) return;
      seen.current = wanted;
      void again();
    };
    look();
    const back = AppState.addEventListener("change", (state) => state === "active" && look());
    return () => back.remove();
  }, [again, changes, focused, hidden]);
  useEffect(() => () => now.current?.abort(), []);

  const active = useActive();
  const asked = useRef(0);
  useEffect(() => {
    if (read.problem?.code !== "device_waiting") {
      asked.current = 0;
      return;
    }
    if (reading || !focused || !active) return;
    const timer = setTimeout(() => {
      asked.current++;
      void again();
    }, pauses[Math.min(asked.current, pauses.length - 1)]! * 1000);
    return () => clearTimeout(timer);
  }, [active, again, focused, read, reading]);

  return { ...read, reading, pulled, again };
}

/** Files that match these words everywhere in the place. Without words it looks for nothing. */
export function useFind(source: FileSource, words: string) {
  const asked = words.trim();
  const [found, setFound] = useState<{ asked: string; files?: Listed; problem?: FilesProblem }>();
  const [tries, setTries] = useState(0);
  const { find } = source;
  useEffect(() => {
    if (!asked || !find) return;
    const turn = new AbortController();
    const timer = setTimeout(() => {
      find(asked, turn.signal)
        .then((files) => !turn.signal.aborted && setFound({ asked, files }))
        .catch((error: unknown) => !turn.signal.aborted && setFound({ asked, problem: asProblem(error) }));
    }, 300);
    return () => {
      clearTimeout(timer);
      turn.abort();
    };
  }, [asked, find, tries]);
  if (!asked || !find) return undefined;
  const answer = found?.asked === asked ? found : undefined;
  return {
    // What the last words found stays until the next answer, so the list doesn't blink.
    files: answer ? answer.files : found?.files,
    problem: answer?.problem,
    finding: !answer,
    again: () => {
      setFound(undefined);
      setTries((count) => count + 1);
    },
  };
}
