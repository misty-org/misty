import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { windowsCaptionSlotId } from "./WindowsTitlebarControls";

export function useCaptionSlot(shellRef: RefObject<HTMLElement | null>, wanted: boolean) {
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  const slotRef = useRef<HTMLElement | null>(null);
  useLayoutEffect(() => {
    const shell = shellRef.current;
    if (!wanted || !shell) {
      slotRef.current = null;
      setSlot(null);
      return;
    }
    const find = () => {
      if (slotRef.current?.isConnected) return;
      const next = document.getElementById(windowsCaptionSlotId);
      if (next === slotRef.current) return;
      slotRef.current = next;
      setSlot(next);
    };
    find();
    const observer = new MutationObserver(find);
    observer.observe(shell, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, [shellRef, wanted]);
  return slot;
}
