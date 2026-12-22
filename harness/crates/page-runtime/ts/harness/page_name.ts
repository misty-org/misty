import { computeAccessibleName } from "dom-accessibility-api";

// Accessible names by the accname rules. While a snapshot is being built, computed styles are
// kept, since every ancestor of every element is asked for its style many times over.
const P = ((globalThis as any).__mistyAgentPageV1 ??= {});
let styles: WeakMap<Element, CSSStyleDeclaration> | null = null;

const styleOf = (el: Element, pseudo?: string | null) => {
  const view = el.ownerDocument.defaultView!;
  if (pseudo || !styles) return view.getComputedStyle(el, pseudo);
  let style = styles.get(el);
  if (!style) styles.set(el, (style = view.getComputedStyle(el)));
  return style;
};

P.accessibleName = (el: Element) => computeAccessibleName(el, { getComputedStyle: styleOf as typeof getComputedStyle });

P.withStyles = (run: () => unknown) => {
  styles = new WeakMap();
  try {
    return run();
  } finally {
    styles = null;
  }
};
