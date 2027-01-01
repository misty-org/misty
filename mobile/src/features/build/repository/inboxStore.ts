// The pull requests and issues of the open Space's repositories, on every computer of the owner. Each computer reads its
// own, with the sign-in it has there.
import { appendTrackerPage, type TrackerResult } from "@misty/core/git/trackerPages";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { trackerProvider } from "@misty/core/tasks/teamSource";
import { readTrackerViews, type TrackerState, type TrackerView } from "@misty-ui/shared/review";
import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { findFolder, projectAt } from "@/features/build/workspaces/projects";
import { useChats } from "@/state/chatStore";
import { reasonOf } from "@/state/reason";
import { keptOnPhone } from "@/state/kept";
import { useStore } from "@/state/store";
import { forgeAt } from "./reviewStore";

export type InboxSource = "prs" | "issues";
/** A repository, by the workspace that opens it. */
export type InboxProject = { id: string; name: string; computer: string };
type Listing = {
  projects: InboxProject[];
  /** A repository that is kept somewhere other than GitHub or GitLab has neither a page nor a message. */
  results: Record<string, TrackerResult>;
  /** How many are still being read. */
  pending: number;
  /** Computers whose repositories couldn't be listed. */
  unread: { name: string; message: string }[];
};

const nothing: Listing = { projects: [], results: {}, pending: 0, unread: [] };
const useListings = create<Record<string, Listing>>(() => ({}));
const latest = new Map<string, symbol>();
const keyOf = (space: string, source: InboxSource, state: TrackerState) =>
  `${space} ${source} ${state}`;

/** A Space's repositories on every computer that is awake, one workspace for each. */
async function findProjects(space: string) {
  const computers = useStore.getState().computers.filter((computer) => computer.online);
  const unread: Listing["unread"] = [];
  const found = await Promise.all(
    computers.map(async ({ id, name }) => {
      try {
        const { repositories } = await askApp(id, "workspaces.list", { space });
        return repositories.flatMap((repository): InboxProject[] => {
          const workspace = repository.git
            ? (repository.workspace ??
              repository.checkouts.find((checkout) => checkout.workspace)?.workspace)
            : undefined;
          return workspace ? [{ id: workspace, name: repository.name, computer: name }] : [];
        });
      } catch (error) {
        unread.push({ name, message: reasonOf(error) });
        return [];
      }
    }),
  );
  return { projects: found.flat(), unread };
}

async function readPage(
  { id }: InboxProject,
  source: InboxSource,
  state: TrackerState,
  before: TrackerResult | undefined,
): Promise<TrackerResult> {
  try {
    const folder = await findFolder(id);
    if (!before?.page) {
      const origin = (await projectAt(folder).gitRemotesList()).find(
        (remote) => remote.name === "origin",
      );
      if (!trackerProvider(origin?.fetchUrl)) return {};
    }
    return appendTrackerPage(
      before,
      await forgeAt(folder).trackerList(
        "",
        "",
        null,
        source,
        state,
        before?.page?.next ?? undefined,
      ),
    );
  } catch (error) {
    // What was read before stays, and the next try goes on from there.
    return { ...before, message: reasonOf(error) };
  }
}

/** Reads `all` again, only what is `missing` or failed, or `more` of each repository, up to so many pages. */
async function readInbox(
  space: string,
  source: InboxSource,
  state: TrackerState,
  what: "all" | "missing" | "more",
  without: readonly string[] = [],
  pages = 1,
) {
  const key = keyOf(space, source, state);
  const mine = Symbol();
  latest.set(key, mine);
  const current = () => latest.get(key) === mine;
  const listing = () => useListings.getState()[key] ?? nothing;
  const put = (change: Partial<Listing>) =>
    useListings.setState({ [key]: { ...listing(), ...change } });
  let { projects } = listing();
  put({ pending: Math.max(1, projects.length) });
  if (what !== "more" || !projects.length) {
    const found = await findProjects(space);
    if (!current()) return;
    projects = found.projects;
    put(found);
  }
  const jobs = projects.filter(({ id }) => {
    const result = listing().results[id];
    if (without.includes(id)) return false;
    if (!result || what === "all") return true;
    return what === "more"
      ? !result.message && Boolean(result.page?.next)
      : Boolean(result.message);
  });
  put({ pending: jobs.length });
  const work = async () => {
    for (let job = jobs.shift(); job; job = jobs.shift()) {
      let result = what === "all" ? undefined : listing().results[job.id];
      for (let left = pages; left > 0; left -= 1) {
        result = await readPage(job, source, state, result);
        if (!current()) return;
        put({ results: { ...listing().results, [job.id]: result } });
        if (result.message || !result.page?.next) break;
      }
      put({ pending: listing().pending - 1 });
    }
  };
  await Promise.all([work(), work(), work()]);
}

/** What each repository has, read when the page opens and again when a computer comes back. */
export function useInbox(source: InboxSource, state: TrackerState) {
  const space = useChats((all) => all.spaceId);
  const listing = useListings((all) => all[keyOf(space, source, state)]) ?? nothing;
  const online = useStore((all) =>
    all.computers
      .filter((computer) => computer.online)
      .map((computer) => computer.id)
      .sort()
      .join(" "),
  );
  useEffect(() => void readInbox(space, source, state, "missing"), [online, source, space, state]);
  return {
    ...listing,
    refresh: () => readInbox(space, source, state, "all"),
    retry: () => readInbox(space, source, state, "missing"),
    more: (without: readonly string[]) => readInbox(space, source, state, "more", without),
  };
}

/** A search looks at what was read, so it reads a little further in every repository by itself. */
export function useSearchFurther(
  source: InboxSource,
  state: TrackerState,
  search: string,
  without: readonly string[],
) {
  const space = useChats((all) => all.spaceId);
  const hidden = JSON.stringify(without);
  useEffect(() => {
    if (!search) return;
    const timer = setTimeout(
      () => void readInbox(space, source, state, "more", JSON.parse(hidden) as string[], 4),
      300,
    );
    return () => clearTimeout(timer);
  }, [hidden, search, source, space, state]);
}

type Views = Record<InboxSource, TrackerView[]>;
const readViews = (kept: unknown, prs: boolean) => {
  try {
    return readTrackerViews(kept ?? [], prs);
  } catch {
    return [];
  }
};

/** Filters someone saved by name. They stay on this phone. */
export const useInboxViews = create<Views>()(
  persist((): Views => ({ prs: [], issues: [] }), {
    name: "inbox_views",
    storage: keptOnPhone<Views>(),
    merge: (kept) => {
      const { prs, issues } = (kept ?? {}) as Partial<Record<InboxSource, unknown>>;
      return { prs: readViews(prs, true), issues: readViews(issues, false) };
    },
  }),
);

export const saveViews = (
  source: InboxSource,
  change: (views: readonly TrackerView[]) => TrackerView[],
) =>
  useInboxViews.setState((state) => ({
    [source]: readTrackerViews(change(state[source]), source === "prs"),
  }));

export const forgetInbox = () => {
  latest.clear();
  useListings.setState({}, true);
  useInboxViews.setState({ prs: [], issues: [] });
};
