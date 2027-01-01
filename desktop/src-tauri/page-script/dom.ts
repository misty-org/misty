// The browser's own ways to read a page. A page can name a form field "querySelector" or an image
// "activeElement", and that name then hides the real one on its form or document, in this world too.
// Whatever decides what a click does, or finds the control under it, reads through these.
const getter = (proto: object, name: string): ((node: any) => any) => {
  const read = Object.getOwnPropertyDescriptor(proto, name)!.get!;
  return (node) => read.call(node);
};

export const parentOf = getter(Node.prototype, "parentElement");
export const activeOf = getter(Document.prototype, "activeElement");
export const fieldsOf = getter(HTMLFormElement.prototype, "elements");

export const attr = (el: any, name: string): string | null =>
  Element.prototype.getAttribute.call(el, name);
export const one = (el: any, selector: string): any =>
  Element.prototype.querySelector.call(el, selector);
export const every = (selector: string): any[] => [
  ...Document.prototype.querySelectorAll.call(document, selector),
];
export const fits = (el: any, selector: string): boolean =>
  Element.prototype.matches.call(el, selector);

/** What is on top at a point, also inside web components. */
export const hitAt = (doc: any, x: number, y: number): any => {
  let hit: any = Document.prototype.elementFromPoint.call(doc, x, y);
  for (let depth = 0; hit?.shadowRoot && depth < 16; depth++) {
    const inner = hit.shadowRoot.elementFromPoint(x, y);
    if (!inner || inner === hit) break;
    hit = inner;
  }
  return hit;
};

/** The element around one, leaving a web component through its host. */
export const up = (el: any): any => parentOf(el) ?? (el.getRootNode() as any).host ?? null;

/** The nearest element that fits a selector: this one, or one around it. */
export const around = (el: any, selector: string): any => {
  for (let node = el; node; node = up(node)) if (fits(node, selector)) return node;
  return null;
};
