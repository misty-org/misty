import { createContext, useContext, useEffect, useRef } from "react";

/** What the page's header shows while a file is being edited. */
export type EditFrame = { canUndo: boolean; canRedo: boolean; undo: () => void; redo: () => void; done: () => void };

export const FrameContext = createContext<(frame?: EditFrame) => void>(() => undefined);

/** Turns the header into Undo, Redo and Done for as long as `on`. */
export function useEditFrame(on: boolean, { canUndo, canRedo, ...acts }: EditFrame) {
  const show = useContext(FrameContext);
  const latest = useRef(acts);
  useEffect(() => {
    latest.current = acts;
  });
  useEffect(() => {
    if (!on) return show(undefined);
    show({ canUndo, canRedo, undo: () => latest.current.undo(), redo: () => latest.current.redo(), done: () => latest.current.done() });
  }, [canRedo, canUndo, on, show]);
  useEffect(() => () => show(undefined), [show]);
}
