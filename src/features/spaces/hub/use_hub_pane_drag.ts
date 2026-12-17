import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";

export function useHubPaneDrag(workspaceId: string, swapPanes: (from: string, to: string) => void) {
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [dropTargetKey, setDropTargetKey] = useState<string | null>(null);
  const suppressClickRef = useRef(false);
  const dragGhostRef = useRef<HTMLElement | null>(null);
  const dragPosRef = useRef({ x: 0, y: 0 });

  const cancelRef = useRef<(() => void) | null>(null);
  useEffect(() => () => cancelRef.current?.(), [workspaceId]);
  const startPaneDrag = useCallback(
    (paneKey: string, event: ReactPointerEvent<HTMLElement>) => {
      if (event.button !== 0) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, textarea, button, a, [contenteditable], .xterm")) return;
      cancelRef.current?.();
      const previous = {
        userSelect: document.body.style.userSelect,
        cursor: document.body.style.cursor,
      };
      const root = event.currentTarget.closest("[data-hub-dashboard]");
      const startX = event.clientX;
      const startY = event.clientY;
      let started = false;
      let hovered: string | null = null;
      let rafId = 0;
      let lastX = startX;
      let lastY = startY;

      const paneAt = (x: number, y: number): string | null => {
        const elements = document.elementsFromPoint(x, y);
        for (const el of elements) {
          const tile = (el as HTMLElement).closest?.("[data-hub-pane]") as HTMLElement | null;
          const key = tile?.dataset.hubPane;
          if (key && tile && root?.contains(tile)) return key;
        }
        return null;
      };

      const cleanup = () => {
        if (rafId) cancelAnimationFrame(rafId);
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onCancel);
        window.removeEventListener("blur", onCancel);
        cancelRef.current = null;
        if (started) {
          document.body.style.userSelect = previous.userSelect;
          document.body.style.cursor = previous.cursor;
        }
        setDraggingKey(null);
        setDropTargetKey(null);
      };

      const onMove = (moveEvent: PointerEvent) => {
        lastX = moveEvent.clientX;
        lastY = moveEvent.clientY;
        if (!started) {
          if (Math.hypot(lastX - startX, lastY - startY) < 6) return;
          started = true;
          dragPosRef.current = { x: lastX, y: lastY };
          setDraggingKey(paneKey);
          document.body.style.userSelect = "none";
          document.body.style.cursor = "grabbing";
        }
        dragPosRef.current = { x: lastX, y: lastY };
        if (dragGhostRef.current) {
          dragGhostRef.current.style.transform = `translate3d(${lastX - 24}px, ${lastY - 20}px, 0)`;
        }
        if (!rafId) {
          rafId = requestAnimationFrame(() => {
            rafId = 0;
            const over = paneAt(lastX, lastY);
            const nextHovered = over && over !== paneKey ? over : null;
            if (nextHovered !== hovered) {
              hovered = nextHovered;
              setDropTargetKey(nextHovered);
            }
          });
        }
      };

      const onUp = (upEvent: PointerEvent) => {
        const finalTarget = started ? (paneAt(upEvent.clientX, upEvent.clientY) ?? hovered) : null;
        cleanup();
        if (started) {
          suppressClickRef.current = true;
          setTimeout(() => {
            suppressClickRef.current = false;
          }, 0);
          if (finalTarget && finalTarget !== paneKey) swapPanes(paneKey, finalTarget);
        }
      };

      const onCancel = () => cleanup();

      cancelRef.current = cleanup;
      window.addEventListener("blur", onCancel);
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onCancel);
    },
    [swapPanes],
  );

  return { draggingKey, dropTargetKey, suppressClickRef, dragGhostRef, dragPosRef, startPaneDrag };
}
