/** Room left between the caret and the edges it may not hide behind. */
const room = 16;

const scrollerOf = (from: Element | null) => {
  for (let at = from; at && at !== document.body; at = at.parentElement)
    if (at.scrollHeight > at.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(at).overflowY)) return at;
  return null;
};

function caret(): DOMRect | null {
  const selection = window.getSelection();
  if (!selection?.rangeCount || !selection.isCollapsed) return null;
  const range = selection.getRangeAt(0);
  const rect = range.getClientRects()[0];
  if (rect) return rect;
  // An empty line has no text to measure, so its block stands in.
  const at = range.startContainer.childNodes[range.startOffset] ?? range.startContainer;
  return (at instanceof Element ? at : at.parentElement)?.getBoundingClientRect() ?? null;
}

/**
 * Ends the page where the keyboard starts and keeps the caret above `bar`, the row of buttons on the keyboard.
 * The page never scrolls as a whole, so iOS can't do this itself.
 */
export function followKeyboard(root: HTMLElement, bar: string) {
  const view = window.visualViewport;
  if (!view) return;
  let frame = 0;
  const reveal = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      const focused = document.activeElement;
      if (!(focused instanceof HTMLElement) || !focused.isContentEditable) return;
      const at = caret();
      const scroller = scrollerOf(focused);
      if (!at || !scroller) return;
      const { top, bottom } = scroller.getBoundingClientRect();
      const end = Math.min(bottom, document.querySelector(bar)?.getBoundingClientRect().top ?? bottom);
      if (at.bottom > end - room) scroller.scrollTop += at.bottom - end + room;
      else if (at.top < top + room) scroller.scrollTop -= top + room - at.top;
    });
  };
  view.addEventListener("resize", () => {
    root.style.height = view.height < window.innerHeight - 1 ? `${view.height}px` : "";
    window.scrollTo(0, 0);
    reveal();
    // The row of buttons moves up a moment after the keyboard does.
    window.setTimeout(reveal, 120);
  });
  document.addEventListener("selectionchange", reveal);
}
