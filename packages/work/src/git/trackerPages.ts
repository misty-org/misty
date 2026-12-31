import type { TrackerPage, TrackerState } from "@misty-ui/shared/review";

/** One item in a list across projects. */
export type TrackerTarget = {
  projectId: string;
  url: string;
  number: number;
  filter: TrackerState;
};

export type LocalTrackerTarget = TrackerTarget & {
  tracker?: { account: string; remote: string };
};

export interface TrackerResult {
  page?: TrackerPage;
  cursors?: ReadonlySet<string>;
  message?: string;
}

// A provider may move a row across a page boundary when someone opens a new
// issue. Update the copy we have, without duplicating or moving its selection.
export function appendTrackerPage(
  previous: TrackerResult | undefined,
  page: TrackerPage,
): TrackerResult {
  const earlier = previous?.page;
  if (earlier && (earlier.repository !== page.repository || earlier.viewer !== page.viewer)) {
    return { message: "Repository or sign-in changed. Refresh to read this project again." };
  }
  const cursors = new Set(previous?.cursors);
  if (page.next && cursors.has(page.next)) {
    return { ...previous, message: "The provider repeated a page. Refresh this list." };
  }
  if (page.next) cursors.add(page.next);
  const items = new Map(earlier?.items.map((item) => [item.number, item]));
  for (const row of page.items) {
    const existing = items.get(row.number);
    if (existing && existing.url !== row.url) {
      return { message: "The provider returned conflicting links. Refresh this list." };
    }
    items.set(row.number, row);
  }
  return { page: { ...page, items: [...items.values()] }, cursors };
}

export async function includeTrackerSelection<T extends { number: number; url: string }>(
  list: T[],
  target: LocalTrackerTarget,
  checkout: string,
  read: (
    account: string,
    folder: string,
    remote: string,
    filter: TrackerState,
    item: TrackerTarget,
  ) => Promise<T>,
): Promise<T[] | null> {
  const existing = list.find((item) => item.number === target.number);
  if (existing) return existing.url === target.url ? list : null;
  if (!target.tracker) return null;
  const { account, remote } = target.tracker;
  const extra = await read(account, checkout, remote, target.filter, target);
  return extra.number === target.number && extra.url === target.url ? [extra, ...list] : null;
}
