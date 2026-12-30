import { useCallback, useState } from "react";
import type { ArtifactTextSession } from "./artifact_text_find_store";
import type { ArtifactFindOptions } from "./artifact_text_replace";

/** What is typed and chosen in the find bar, kept with the artifact's session. */
export function useArtifactFindFields(session: ArtifactTextSession, editable: boolean) {
  const [query, setQueryState] = useState(() => session.query);
  const [replacement, setReplacementState] = useState(() => session.replacement);
  const [replacing, setReplacingState] = useState(() => session.replacing && editable);
  const [options, setOptionsState] = useState<ArtifactFindOptions>(() => ({ ...session.options }));
  const [current, setCurrentState] = useState(() => session.current);

  const setQuery = useCallback(
    (value: string) => {
      session.query = value;
      setQueryState(value);
    },
    [session],
  );
  const setReplacement = useCallback(
    (value: string) => {
      session.replacement = value;
      setReplacementState(value);
    },
    [session],
  );
  const setReplacing = useCallback(
    (next: boolean | ((was: boolean) => boolean)) => {
      setReplacingState((was) => {
        const value = typeof next === "function" ? next(was) : next;
        session.replacing = value;
        return value;
      });
    },
    [session],
  );
  const setOptions = useCallback(
    (next: (was: ArtifactFindOptions) => ArtifactFindOptions) => {
      setOptionsState((was) => {
        const value = next(was);
        session.options = value;
        return value;
      });
    },
    [session],
  );
  const setCurrent = useCallback(
    (next: number | ((was: number) => number)) => {
      setCurrentState((was) => {
        const value = typeof next === "function" ? next(was) : next;
        session.current = value;
        return value;
      });
    },
    [session],
  );

  return {
    query,
    setQuery,
    replacement,
    setReplacement,
    replacing,
    setReplacing,
    options,
    setOptions,
    current,
    setCurrent,
  };
}
