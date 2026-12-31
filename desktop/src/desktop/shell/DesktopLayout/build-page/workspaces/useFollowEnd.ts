import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { observeScrollContent, observeScrollIntent } from "@misty-ui/desktop";

const endThreshold = 2;
/** Long enough for an opened step to reach its full height. */
const openingMs = 400;

const endOf = (element: HTMLElement) => element.scrollHeight - element.clientHeight;

/**
 * Keeps a chat on its newest line while the reply grows. Scrolling up or opening a step stops it,
 * and returning to the end starts it again.
 */
export function useFollowEnd() {
  const [element, transcriptRef] = useState<HTMLDivElement | null>(null);
  const place = useRef({ following: true, top: 0, end: 0 });

  const toEnd = useCallback(() => {
    if (!element) return;
    element.scrollTop = element.scrollHeight;
    place.current = { following: true, top: element.scrollTop, end: endOf(element) };
  }, [element]);
  /** Moves by what was added above, so the reader keeps their place. */
  const shift = useCallback(
    (by: number) => {
      if (!element) return;
      element.scrollTop += by;
      place.current = { ...place.current, top: element.scrollTop, end: endOf(element) };
    },
    [element],
  );
  const following = useCallback(() => place.current.following, []);

  useLayoutEffect(() => {
    if (!element) return;
    let openingUntil = 0;
    const remember = (now: boolean) => {
      place.current = { following: now, top: element.scrollTop, end: endOf(element) };
    };
    const intent = observeScrollIntent(element, () =>
      remember(element.scrollTop >= endOf(element) - endThreshold),
    );
    const stop = observeScrollContent(element, () => {
      if (!element.clientHeight) return;
      const before = place.current;
      const { scrollTop } = element;
      if (performance.now() < openingUntil) return remember(false);
      let follow = before.following;
      // Closing a step also lowers the position, so only a reader moving up counts.
      if (scrollTop < before.top && intent.movingUp()) follow = false;
      else if (scrollTop >= before.end - endThreshold) follow = true;
      if (follow && scrollTop < endOf(element) - endThreshold)
        element.scrollTop = element.scrollHeight;
      remember(follow);
    });
    const opened = (event: MouseEvent) => {
      if (event.target instanceof Element && event.target.closest("[aria-expanded]"))
        openingUntil = performance.now() + openingMs;
    };
    element.addEventListener("click", opened);
    return () => {
      element.removeEventListener("click", opened);
      intent.disconnect();
      stop();
    };
  }, [element]);

  return { element, transcriptRef, toEnd, shift, following };
}
