import { useCallback, useRef, useState } from "react";
import { slideParts, slideWords, type OfficeFile, type SlideParts, type SlideShape, type SlideWords, type SlidesInfo } from "../../../../modules/office";
import type { Spot } from "./KeyboardInput";
import type { Keeper } from "./keeper";

/** The slide being changed, and what is chosen on it. */
export type Scene = {
  at: number;
  parts: SlideParts;
  shape?: SlideShape;
  /** The words being written in the chosen shape. */
  words?: SlideWords;
  /** How the chosen shape's words look, written in or not. */
  format?: SlideWords["format"];
  /** The chosen cell of a table. */
  cell?: { row: number; col: number };
};
type Chosen = { at?: number; node?: number; range?: { start: number; end: number }; cell?: Scene["cell"] };

// The engine counts whole characters, and a TextInput counts an emoji as two or more.
const wide = /[\uD800-\uDBFF]/;
export const toUnits = (text: string, count: number) => (wide.test(text) ? [...text].slice(0, count).join("").length : count);
export const toCount = (text: string, units: number) => (wide.test(text) ? [...text.slice(0, units)].length : units);

/** A line break inside a paragraph, as the engine and as the keyboard's field have it. */
export const fromField = (text: string) => text.replace(/\u2028/g, "\v");
export const spotOf = (at: number, node: number, { text, start, end }: SlideWords): Spot => ({
  key: `${at}-${node}`,
  text: text.replace(/\v/g, "\u2028"),
  start: toUnits(text, start),
  end: toUnits(text, end),
});

/** The word around a place, counted in characters. */
export function wordAt(text: string, place: number) {
  const letters = [...text];
  const inWord = (at: number) => /[\p{L}\p{N}\p{M}'’_]/u.test(letters[at] ?? "");
  let start = Math.min(place, letters.length);
  if (!inWord(start) && inWord(start - 1)) start--;
  let end = start;
  while (inWord(start - 1)) start--;
  while (inWord(end)) end++;
  return { start, end };
}

/** A pause this long starts a new step to undo. */
const pause = 2000;

/** Changes a deck one step after another, and says what to draw again and what is chosen now. */
export function useSlideWriter(deck: OfficeFile<"slides">, format: string, keep?: Keeper) {
  const [info, setInfo] = useState<SlidesInfo>(deck.opened);
  const [scene, setScene] = useState<Scene>();
  const [problem, setProblem] = useState<string>();
  /** What each slide was last drawn for. A slide without its own has the one for them all. */
  const [drawn, setDrawn] = useState<{ all: number; slides: Record<number, number> }>({ all: 0, slides: {} });
  const chosen = useRef<Chosen>({});
  /** The scene as last read. Keys can come before it is on screen. */
  const latest = useRef<Scene>(undefined);
  const line = useRef<Promise<unknown>>(Promise.resolve());
  const turn = useRef(0);
  const revision = useRef(deck.opened.revision);
  /** When a letter was last typed, until something else is done. */
  const typed = useRef(0);
  /** Puts words in the deck that are still in a field of their own. */
  const pending = useRef<() => void>(undefined);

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

  /** Reads what is chosen from the engine again. What is gone is no longer chosen. */
  const read = useCallback(async () => {
    const { at, node, range, cell } = chosen.current;
    if (at === undefined) {
      latest.current = undefined;
      return void setScene(undefined);
    }
    const parts = await slideParts(deck, at);
    const shape = parts.shapes.find((item) => item.node === node);
    const length = shape?.length ?? undefined;
    const words = shape && length !== undefined ? await slideWords(deck, at, shape.node, range?.start ?? 0, range?.end ?? length) : undefined;
    const table = shape?.table;
    const next: Scene = {
      at,
      parts,
      shape,
      words: range && words,
      format: words?.format,
      cell: cell && table && cell.row < table.rows.length - 1 && cell.col < table.cols.length - 1 ? cell : undefined,
    };
    chosen.current = { at, node: shape?.node, range: next.words && { start: next.words.start, end: next.words.end }, cell: next.cell };
    latest.current = next;
    setScene(next);
    return next;
  }, [deck]);

  /** Letters typed one after another are undone together. This ends such a run. */
  const rest = useCallback(async () => {
    if (typed.current) await deck.act("text_break_typing");
    typed.current = 0;
  }, [deck]);

  const choose = useCallback(
    (next: Chosen) =>
      inLine(async () => {
        await rest();
        chosen.current = next;
        return read();
      }),
    [inLine, read, rest],
  );

  const took = useCallback(
    (next: SlidesInfo, every: boolean, at = chosen.current.at) => {
      setInfo(next);
      if (next.revision === revision.current && !every) return;
      revision.current = next.revision;
      const now = ++turn.current;
      setDrawn(({ all, slides }) => (every || at === undefined ? { all: now, slides: {} } : { all, slides: { ...slides, [at]: now } }));
      keep?.changed(async (uri) => (await deck.save(format, uri)).size);
    },
    [deck, format, keep],
  );

  /** Changes the chosen slide. `then` says what is chosen after it, from what the engine answered. */
  const act = useCallback(
    (action: string, payload?: Record<string, unknown>, then?: (extra: Record<string, unknown>) => Chosen, every = false) => {
      pending.current?.();
      return inLine(async () => {
        if (!payload?.typing || Date.now() - typed.current > pause) await rest();
        if (payload?.typing) typed.current = Date.now();
        const { info: next, extra } = await deck.act(action, { slide: chosen.current.at, ...payload });
        took(next, every, payload?.slide as number | undefined);
        if (then) chosen.current = then((extra ?? {}) as Record<string, unknown>);
        return read();
      });
    },
    [deck, inLine, read, rest, took],
  );
  /** Asks the engine something about the chosen slide. */
  const ask = useCallback((action: string, payload: Record<string, unknown>) => inLine(async () => (await deck.act(action, payload)).extra), [deck, inLine]);

  const history = (step: "undo" | "redo") => {
    pending.current?.();
    void inLine(async () => {
      typed.current = 0;
      const next = await deck[step]();
      const { at } = chosen.current;
      if (at !== undefined) chosen.current.at = Math.min(at, next.slides.length - 1);
      took(next, true);
      await read();
    });
  };

  return {
    info,
    scene,
    latest,
    problem,
    pending,
    choose,
    act,
    ask,
    nameOf: (index: number) => `${deck.session}-${drawn.slides[index] ?? drawn.all}`,
    undo: () => history("undo"),
    redo: () => history("redo"),
  };
}
export type SlideWriter = ReturnType<typeof useSlideWriter>;
