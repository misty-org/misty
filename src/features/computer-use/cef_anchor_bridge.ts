import { buddyAPI } from "./buddy_api";

/**
 * Tier 2 DOM scroll-lock bridge for Misty's own CEF `Browser` views.
 * Binds a CSS selector inside a target document and streams bounding rects to Buddy's
 * sticky anchor engine on scroll/resize (via `requestAnimationFrame`) so 2D screen drawings
 * stay pixel-locked without any LLM re-queries.
 */
export function attachCefDomAnchor(doc: Document, selector: string): () => void {
  let rafId = 0;

  const push = () => {
    rafId = 0;
    const el = doc.querySelector(selector);
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const win = doc.defaultView;
    void buddyAPI
      .domAnchorUpdate({
        selector,
        x: rect.left,
        y: rect.top,
        width: rect.width,
        height: rect.height,
        viewportWidth: win?.innerWidth,
        viewportHeight: win?.innerHeight,
      })
      .catch(() => undefined);
  };

  const schedule = () => {
    if (rafId !== 0) return;
    rafId = requestAnimationFrame(push);
  };

  const win = doc.defaultView;
  doc.addEventListener("scroll", schedule, { passive: true, capture: true });
  win?.addEventListener("resize", schedule, { passive: true });
  schedule();

  return () => {
    if (rafId !== 0) cancelAnimationFrame(rafId);
    doc.removeEventListener("scroll", schedule, { capture: true });
    win?.removeEventListener("resize", schedule);
  };
}
