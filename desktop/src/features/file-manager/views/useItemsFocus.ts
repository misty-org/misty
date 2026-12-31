import { useEffect, useLayoutEffect, useRef } from "react";
import { collectionItemDomId } from "@misty-ui/desktop";

const overlays = "[role='menu'], [role='dialog'], [role='alertdialog']";

/**
 * Keeps the keyboard in the Items area: when the focused row goes (it was moved to the Trash) or
 * the arrow keys move past it, the area itself takes the focus and names the current item.
 */
export function useItemsFocus(
  area: HTMLElement | null,
  items: readonly unknown[],
  idBase: string,
  lead: string | undefined,
) {
  const last = useRef<Element | null>(null);
  useEffect(() => {
    if (!area) return;
    const heard = (event: FocusEvent) => {
      const target = event.target as Element;
      if (area.contains(target)) last.current = target;
      else if (!target.closest(overlays)) last.current = null;
    };
    document.addEventListener("focusin", heard);
    return () => document.removeEventListener("focusin", heard);
  }, [area]);
  useLayoutEffect(() => {
    if (!area) return;
    const active = document.activeElement;
    const lost = (!active || active === document.body) && last.current && !last.current.isConnected;
    const row =
      active && active !== area && area.contains(active)
        ? active.closest("tr, [role='row']")
        : null;
    const passed = lead !== undefined && row?.id && row.id !== collectionItemDomId(idBase, lead);
    if (lost || passed) area.focus({ preventScroll: true });
  }, [area, items, idBase, lead]);
}
