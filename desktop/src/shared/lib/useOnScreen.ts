import { useEffect, useState, type RefObject } from "react";

/** Whether something is really on screen. A tool behind another one, or in a hidden tab, isn't. */
export function useOnScreen(target: RefObject<HTMLElement | null>): boolean {
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const element = target.current;
    if (!element) return;
    const watch = new IntersectionObserver((entries) => {
      setSeen(entries.some((entry) => entry.isIntersecting));
    });
    watch.observe(element);
    return () => watch.disconnect();
  }, [target]);
  return seen;
}
