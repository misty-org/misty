import { create } from "zustand";

const legacyKey = "misty:project-repo-checkouts:v1";
type CheckoutOwner = {
  account: string;
  profile: string;
  spaceId: string | null;
};
type Verify = (account: string, path: string) => Promise<boolean>;
type Links = Record<string, string>;
type StoredLinks = Record<string, string | null>;

function absoluteFolder(path: unknown): path is string {
  return (
    typeof path === "string" &&
    /^(?:\/|[a-zA-Z]:[\\/]|\\\\)/.test(path) &&
    !path.includes("\0") &&
    !path.split(/[\\/]/).includes("..")
  );
}

function records(key: string): StoredLinks {
  try {
    const parsed: unknown = JSON.parse(window.localStorage.getItem(key) ?? "{}");
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    return Object.fromEntries(
      Object.entries(parsed).filter(
        ([, path]) => absoluteFolder(path) || (key !== legacyKey && path === null),
      ),
    );
  } catch {
    return {};
  }
}

function linkedFolders(links: StoredLinks): Links {
  return Object.fromEntries(
    Object.entries(links).filter((pair): pair is [string, string] => pair[1] !== null),
  );
}

function persist(key: string, links: StoredLinks): boolean {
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
  setCheckout(projectId: string, folder: string): void;
  linkIfFree(projectId: string, folder: string): boolean;
  clearCheckout(projectId: string): void;
  restore(spaceId: string, projects: readonly { id: string; space_id: string }[]): void;
}

let nextGeneration = 0;

// The account, profile and Space own the association. Windows for the same
// owner share links. A late folder picker must never write through to a new owner.
function forOwner(
  key: string | null,
  owner?: CheckoutOwner,
  verify?: Verify,
): ProjectRepositoryState {
  const checking = new Set<string>();
  let pending: StoredLinks | undefined;
  function current() {
    return pending ?? (key ? records(key) : useProjectRepositoryStore.getState().byProjectId);
  }
  function write(id: string, path: string | undefined, migrating: boolean, onlyIfFree = false) {
    const store = useProjectRepositoryStore.getState();
    if (store.setCheckout !== save) return;
    if (!id || (path !== undefined && !absoluteFolder(path))) return;
    // Read at write time in case another window updated a different project
    // before the browser delivered its storage event.
    const links = current();
    if (onlyIfFree && links[id] && links[id] !== path) return;
    if (migrating && Object.hasOwn(links, id)) return;
    const old = records(legacyKey);
    if (migrating && old[id] !== path) return;
    const next: StoredLinks = { ...links, [id]: path ?? null };
    // A null entry suppresses a future automatic restore after unlinking,
    // without erasing someone else's unverified pre-migration selection.
    if (!path && !Object.hasOwn(old, id)) delete next[id];
    checking.delete(id);
    if (key) {
      pending = persist(key, next) ? undefined : next;
      if (migrating && !pending) {
        delete old[id];
        persist(legacyKey, old);
      }
    }
    useProjectRepositoryStore.setState({ byProjectId: linkedFolders(next) });
    return true;
  }
  function save(id: string, path?: string) {
    write(id, path, false);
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
    byProjectId: key ? linkedFolders(records(key)) : {},
    setCheckout: save,
    linkIfFree: (id, path) => !!key && write(id, path, false, true) === true,
    clearCheckout: (id) => save(id),
    restore(spaceId, projects) {
      if (!owner?.account || !key || !verify || owner.spaceId !== spaceId) return;
      if (useProjectRepositoryStore.getState().setCheckout !== save) return;
      const old = records(legacyKey);
      const known = current();
      for (const project of projects) {
        const id = project.id;
        if (project.space_id !== spaceId || checking.has(id) || !Object.hasOwn(old, id)) continue;
        if (Object.hasOwn(known, id)) continue;
        const path = old[id]!;
        checking.add(id);
        // The old map had no account metadata. Recover an existing selection
        // only when this account can already access it. Never request access.
        void verify(owner.account, path)
          .then((allowed) => {
            if (allowed && checking.has(id)) write(id, path, true);
          })
          .catch(() => {})
          .finally(() => checking.delete(id));
      }
    },
  };
}

export const useProjectRepositoryStore = create<ProjectRepositoryState>(() => forOwner(null));

export function followProjectCheckouts(readOwner: () => CheckoutOwner, verify: Verify) {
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
    useProjectRepositoryStore.setState(forOwner(key, owner, verify), true);
  }
  function storage(event: StorageEvent) {
    if (active && (event.key === active || event.key === null)) {
      useProjectRepositoryStore.setState({ byProjectId: linkedFolders(records(active)) });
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

export function useProjectCheckout(projectId: string | undefined): string | undefined {
  return useProjectRepositoryStore((state) =>
    projectId && Object.hasOwn(state.byProjectId, projectId)
      ? state.byProjectId[projectId]
      : undefined,
  );
}

export function shortRepoName(url: string | undefined): string {
  if (!url) return "";
  const cleaned = url
    .trim()
    .replace(/\/+$/, "")
    .replace(/\.git$/i, "");
  const match = cleaned.match(/[:/]([^/:]+\/[^/:]+)$/);
  return match ? match[1] : cleaned;
}

export function repoWebUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/^https?:\/\//i.test(trimmed)) return trimmed.replace(/\.git$/i, "");
  const ssh = /^git@([^:]+):(.+?)(?:\.git)?$/i.exec(trimmed);
  if (ssh) return `https://${ssh[1]}/${ssh[2]}`;
  return null;
}
