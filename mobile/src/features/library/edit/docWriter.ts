import { useCallback, useEffect, useRef, useState } from "react";
import { docWriting, type DocInfo, type DocWriting, type OfficeFile } from "../../../../modules/office";
import type { Spot } from "./KeyboardInput";
import type { Keeper } from "./keeper";

/** The start is absent when the selection begins in another paragraph. */
export const spotOf = ({ node, text, start, end }: DocWriting): Spot => ({
  key: node,
  text,
  start: start ?? 0,
  end,
  more: start === null,
});

/** Changes a doc one step after another, and says what to draw again and where writing goes on. */
export function useDocWriter(doc: OfficeFile<"docs">, keep: Keeper | undefined, show: (info: DocInfo) => void) {
  const [writing, setWriting] = useState<DocWriting>();
  const [problem, setProblem] = useState<string>();
  /** What each page was last drawn for. A page without its own has the one for them all. */
  const [drawn, setDrawn] = useState<{ all: number; pages: Record<number, number> }>({ all: 0, pages: {} });
  const line = useRef<Promise<unknown>>(Promise.resolve());
  const on = useRef(false);
  const turn = useRef(0);
  const revision = useRef(doc.opened.revision);

  const inLine = useCallback(<Answer,>(work: () => Promise<Answer>): Promise<Answer | undefined> => {
    const done = line.current.then(async () => {
      try {
        const answer = await work();
        setProblem(undefined);
        return answer;
      } catch (error) {
        setProblem(error instanceof Error ? error.message : "This couldn't be changed.");
        return undefined;
      }
    });
    line.current = done;
    return keep?.hold(done) ?? done;
  }, [keep]);

  const save = useCallback(() => keep?.changed(async (uri) => (await doc.save("docx", uri)).size), [doc, keep]);

  const act = useCallback(
    (action: string, payload?: Record<string, unknown>) =>
      inLine(async () => {
        const answer = await doc.act(action, payload);
        const { info, dirtyPages } = answer;
        if (info.revision !== revision.current || dirtyPages.length) {
          show(info);
          const now = ++turn.current;
          setDrawn(({ all, pages }) => ({ all, pages: { ...pages, ...Object.fromEntries(dirtyPages.map((page) => [page, now])) } }));
        }
        if (info.revision !== revision.current) save();
        revision.current = info.revision;
        if (on.current) setWriting(answer.writing);
        return answer;
      }),
    [doc, inLine, save, show],
  );

  const history = (step: "undo" | "redo") =>
    void inLine(async () => {
      const info = await doc[step]();
      revision.current = info.revision;
      show(info);
      setDrawn({ all: ++turn.current, pages: {} });
      if (on.current) setWriting(await docWriting(doc));
      save();
    });

  /** Finds the caret and the pages again after the pages were laid out anew. */
  const look = useCallback(
    () =>
      void inLine(async () => {
        // Pictures of this layout from before an edit no longer show what the doc says.
        if (turn.current) setDrawn({ all: ++turn.current, pages: {} });
        if (on.current) setWriting(await docWriting(doc));
      }),
    [doc, inLine],
  );

  useEffect(() => () => void (on.current = false), []);
  return {
    writing,
    problem,
    drawn,
    act,
    look,
    undo: () => history("undo"),
    redo: () => history("redo"),
    begin: () => void (on.current = true),
    stop: () => {
      on.current = false;
      setWriting(undefined);
    },
  };
}
export type DocWriter = ReturnType<typeof useDocWriter>;
