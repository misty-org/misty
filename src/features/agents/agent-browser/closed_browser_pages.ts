// Orca 298e0587 browser-page-create-actions.ts and browser-page-conversion-actions.ts.
// MIT © 2026 Lovecast Inc. See NOTICE. Deliberately outside browser persistence.
import { create } from "zustand";

interface ClosedPage {
  id: string;
  url: string;
}
interface Ledger {
  pages: Map<string, ClosedPage[]>;
  generation: number;
}
const closed = create<Ledger>(() => ({ pages: new Map(), generation: 0 }));

export function useClosedPage(session: string) {
  return closed((state) => state.pages.get(session)?.[0]);
}
export const currentGeneration = () => closed.getState().generation;

export function recordClosedPage(session: string, page: ClosedPage, generation: number) {
  closed.setState((state) => {
    if (generation !== state.generation) return state;
    const pages = new Map(state.pages);
    const previous = pages.get(session) ?? [];
    pages.delete(session);
    pages.set(session, [page, ...previous.filter((p) => p.id !== page.id)].slice(0, 10));
    // A renderer can outlive many conversations and Space switches.
    if (pages.size > 16) pages.delete(pages.keys().next().value!);
    return { pages };
  });
}

// Read and pop in one update. A stale menu cannot consume a newer close.
export function takeClosedPage(session: string, expected: ClosedPage) {
  let page: ClosedPage | undefined;
  closed.setState((state) => {
    const stack = state.pages.get(session);
    if (!stack || stack[0] !== expected) return state;
    page = stack[0];
    const pages = new Map(state.pages);
    if (stack.length === 1) pages.delete(session);
    else pages.set(session, stack.slice(1));
    return { pages };
  });
  return page;
}

export function forgetClosedPages(session?: string, urls?: readonly string[]) {
  closed.setState((state) => {
    const pages = new Map(state.pages);
    if (!session) pages.clear();
    else {
      const keep = urls && pages.get(session)?.filter((p) => !urls.includes(p.url));
      if (keep?.length) pages.set(session, keep);
      else pages.delete(session);
    }
    // Also invalidate closes still waiting for their native guest to detach.
    return { pages, generation: state.generation + 1 };
  });
}
