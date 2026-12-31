import { cn } from "@misty-ui/desktop";
import { useEffect, useRef, useState, type ReactNode } from "react";

export const REVEAL_FOLD_EVENT = "misty-reveal-fold";

const foldCloseMs = 240;

export function Fold({
  id,
  open,
  onReveal,
  children,
}: {
  id: string;
  open: boolean;
  onReveal?: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [shut, setShut] = useState(!open);
  useEffect(() => {
    if (open) {
      setShut(false);
      return;
    }
    const timer = window.setTimeout(() => setShut(true), foldCloseMs);
    return () => window.clearTimeout(timer);
  }, [open]);
  useEffect(() => {
    const element = ref.current;
    if (!element || !onReveal) return;
    element.addEventListener(REVEAL_FOLD_EVENT, onReveal);
    return () => element.removeEventListener(REVEAL_FOLD_EVENT, onReveal);
  }, [onReveal]);
  return (
    <div
      ref={ref}
      id={id}
      className={cn(
        "agent-progress-fold grid grid-rows-[0fr] transition-[grid-template-rows] duration-[220ms]",
        "data-[open]:grid-rows-[1fr] motion-reduce:transition-none",
      )}
      data-open={open || undefined}
      inert={!open}
    >
      <div className="min-h-0 overflow-hidden" hidden={!open && shut}>
        {children}
      </div>
    </div>
  );
}
