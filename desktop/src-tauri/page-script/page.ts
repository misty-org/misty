// What the page script keeps between calls. It lives in a script world of its own, so the page's
// scripts can neither see nor patch it. The page's content is shared, and never to be trusted.
const KEY = "__mistyAgentPageV1";

// An element whose id is this name would answer to it too, so only a property of its own counts.
if (!Object.hasOwn(globalThis, KEY))
  Object.defineProperty(globalThis, KEY, { value: {}, configurable: true });

export const P: any = (globalThis as any)[KEY];

P.state ??= {
  documentId: "",
  refs: new Map(),
  ids: new WeakMap(),
  next: 1,
  mark: "",
  acted: false,
};
export const S = P.state;
