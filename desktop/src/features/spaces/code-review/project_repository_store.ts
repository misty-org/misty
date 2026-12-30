import { create } from "zustand";

type CheckoutOwner = {
  account: string;
  profile: string;
  spaceId: string | null;
};
type Links = Record<string, string>;

function absoluteFolder(path: unknown): path is string {
  return (
    typeof path === "string" &&
    /^(?:\/|[a-zA-Z]:[\\/]|\\\\)/.test(path) &&
    !path.includes("\0") &&
    !path.split(/[\\/]/).includes("..")
  );
}

function records(key: string): Links {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(key) ?? "{}");
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    return Object.fromEntries(Object.entries(parsed).filter(([, path]) => absoluteFolder(path)));
  } catch {
    return {};
  }
}

function persist(key: string, links: Links): boolean {
  try {
    window.localStorage.setItem(key, JSON.stringify(links));
    return true;
  } catch {
    return false;
  }
}

interface ProjectRepositoryState {
  generation: number;
  viewScope: string | null;
  owns(account: string, spaceId: string, profile?: string): boolean;
  byProjectId: Links;
  setCheckout(teamId: string, folder: string): void;
  clearCheckout(teamId: string): void;
}

let nextGeneration = 0;

// The account, profile and Space own the association. Windows for the same
// owner share links. A late folder picker must never write through to a new owner.
function forOwner(key: string | null, owner?: CheckoutOwner): ProjectRepositoryState {
  let pending: Links | undefined;
  function current() {
    return pending ?? (key ? records(key) : useProjectRepositoryStore.getState().byProjectId);
  }
  function save(id: string, path?: string) {
    const store = useProjectRepositoryStore.getState();
    if (store.setCheckout !== save) return;
    if (!id || (path !== undefined && !absoluteFolder(path))) return;
    // Read at write time in case another window updated a different team
    // before the browser delivered its storage event.
    const next = { ...current() };
    if (path) next[id] = path;
    else delete next[id];
    if (key) pending = persist(key, next) ? undefined : next;
    useProjectRepositoryStore.setState({ byProjectId: next });
  }
  return {
    generation: ++nextGeneration,
    viewScope: key,
    owns: (account, spaceId, profile) =>
      Boolean(
        key &&
        owner?.account === account &&
        owner.spaceId === spaceId &&
        (profile === undefined || profile === owner.profile),
      ),
    byProjectId: key ? records(key) : {},
    setCheckout: save,
    clearCheckout: (id) => save(id),
  };
}

export const useProjectRepositoryStore = create<ProjectRepositoryState>(() => forOwner(null));

export function followProjectCheckouts(readOwner: () => CheckoutOwner) {
  let active: string | null | undefined;
  function sync() {
    // Keep the identity checked by owns() identical to the one encoded in
    // this generation's storage key, even if the caller reuses its object.
    const owner = { ...readOwner() };
    const key =
      owner.account && owner.spaceId
        ? "misty:project-repo-checkouts:v2:" +
          JSON.stringify([owner.account, owner.profile, owner.spaceId])
        : null;
    if (active === key) return;
    active = key;
    useProjectRepositoryStore.setState(forOwner(key, owner), true);
  }
  function storage(event: StorageEvent) {
    if (active && (event.key === active || event.key === null)) {
      useProjectRepositoryStore.setState({ byProjectId: records(active) });
    }
  }
  sync();
  window.addEventListener("storage", storage);
  return {
    sync,
    stop() {
      window.removeEventListener("storage", storage);
      useProjectRepositoryStore.setState(forOwner(null), true);
    },
  };
}

export function useProjectCheckout(teamId: string | undefined): string | undefined {
  return useProjectRepositoryStore((state) =>
    teamId && Object.hasOwn(state.byProjectId, teamId) ? state.byProjectId[teamId] : undefined,
  );
}

export { repoWebUrl, shortRepoName } from "@misty/work/tasks/team_source";
