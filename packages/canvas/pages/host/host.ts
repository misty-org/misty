// Events the engine tells the host app about (a click on a mention or a link, a block link
// copied). The host listens with `onHost`; nothing leaves the page.

type Handler = (values: Record<string, unknown>) => void;

const handlers = new Map<string, Set<Handler>>();
const any = new Set<(id: string, values: Record<string, unknown>) => void>();

export function postToHost(MessageId: string, Values: Record<string, unknown> = {}) {
  handlers.get(MessageId)?.forEach((f) => f(Values));
  any.forEach((f) => f(MessageId, Values));
}

/** Listens to one event; returns the unsubscribe. */
export function onHost(id: string, fn: Handler): () => void {
  let s = handlers.get(id);
  if (!s) handlers.set(id, (s = new Set()));
  s.add(fn);
  return () => void s!.delete(fn);
}

/** Listens to every event; returns the unsubscribe. */
export function onAnyHost(fn: (id: string, values: Record<string, unknown>) => void): () => void {
  any.add(fn);
  return () => void any.delete(fn);
}

export const isEmbedded = false;
