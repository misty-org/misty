// Orca useProjectViewTable and useProjectRowMutations with per-window data.
// No link or private project content is persisted or posted to the Space.
import { useLayoutEffect, useRef, useState } from "react";
import {
  GithubProjectDialog,
  type GithubProjectDirectory,
  type GithubProjectChange,
  type GithubProjectPage,
} from "@misty/ui";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { openSystemExternalLink } from "@/shared/platform/open_external_link";
import { shortRepoName, useProjectRepositoryStore } from "./project_repository_store";

interface Props {
  account: string;
  profile: string;
  spaceId: string;
  remote: string;
}
interface Snapshot {
  url: string;
  page: GithubProjectPage;
  cursors: (string | null)[];
}

export function GithubProjectButton(props: Props) {
  const generation = useProjectRepositoryStore((s) => s.generation);
  return (
    <ScopedProjectButton
      key={JSON.stringify([props.account, props.profile, props.spaceId, props.remote, generation])}
      generation={generation}
      {...props}
    />
  );
}

function ScopedProjectButton({
  account,
  profile,
  spaceId,
  remote,
  generation,
}: Props & { generation: number }) {
  const [directory, setDirectory] = useState<GithubProjectDirectory>();
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string>();
  const active = useRef<symbol | undefined>(undefined);
  useLayoutEffect(
    () => () => {
      active.current = undefined;
    },
    [generation, account, profile, spaceId, remote],
  );
  const owns = () => {
    const state = useProjectRepositoryStore.getState();
    return state.generation === generation && state.owns(account, spaceId, profile);
  };
  const discover = async () => {
    if (!owns() || active.current) return;
    const id = Symbol();
    active.current = id;
    setDirectory(undefined);
    setMessage(undefined);
    setBusy(true);
    try {
      const result = await repositoryForgeAPI.discoverGithubProjects(account, remote);
      if (active.current === id && owns()) setDirectory(result);
    } catch {
      if (active.current === id && owns())
        setMessage("Couldn’t list projects. Check GitHub CLI access or paste a link.");
    } finally {
      if (active.current === id) {
        active.current = undefined;
        setBusy(false);
      }
    }
  };
  const load = async (
    url: string,
    cursors: (string | null)[] = [null],
    expected?: string,
    change?: GithubProjectChange,
  ) => {
    if (!owns() || active.current || cursors.length === 0) return;
    const operation = Symbol();
    active.current = operation;
    const current = () => active.current === operation && owns();
    setBusy(true);
    setMessage(undefined);
    const request = { account, remote, url, cursor: cursors.at(-1) ?? null, expected };
    let changed = false;
    try {
      if (change) {
        await repositoryForgeAPI.changeGithubProjectField(request, change);
        if (!current()) return;
        changed = true;
      }
      const page = await repositoryForgeAPI.githubProject(
        changed ? { ...request, cursor: null, expected: undefined } : request,
      );
      if (!current()) return;
      setSnapshot({ url, page, cursors: changed ? [null] : cursors });
      if (changed) setMessage("GitHub confirmed the change. Showing the first page.");
    } catch {
      if (!current()) return;
      // A write with a lost reply must never leave a live confirmation button.
      if (change) setSnapshot(undefined);
      setMessage(
        changed
          ? "GitHub saved this change. Reopen the project to refresh."
          : change
            ? "Couldn’t confirm the change. Reopen the project and check the field before trying again."
            : "Couldn’t read this project. Check the link, GitHub CLI sign-in and Projects access.",
      );
    } finally {
      if (active.current === operation) {
        active.current = undefined;
        setBusy(false);
      }
    }
  };
  return (
    <GithubProjectDialog
      repository={shortRepoName(remote)}
      directory={directory}
      onDiscover={() => void discover()}
      busy={busy}
      message={message}
      page={snapshot?.page}
      pageIndex={(snapshot?.cursors.length ?? 1) - 1}
      onClose={() => {
        active.current = undefined;
        setSnapshot(undefined);
        setDirectory(undefined);
        setMessage(undefined);
        setBusy(false);
      }}
      onOpen={(url) => {
        if (owns() && snapshot?.page.rows.some((row) => row.url === url))
          void openSystemExternalLink(url).catch(() =>
            setMessage("Couldn’t open the GitHub item."),
          );
      }}
      onView={(url) => void load(url)}
      onRefresh={() => {
        if (snapshot) void load(snapshot.url);
      }}
      onPage={(back) => {
        if (!snapshot) return;
        const { url, cursors, page } = snapshot;
        if (back && cursors.length > 1) void load(url, cursors.slice(0, -1), page.revision);
        else if (!back && page.next && !cursors.includes(page.next))
          void load(url, [...cursors, page.next], page.revision);
      }}
      onChange={(change) => {
        if (snapshot) void load(snapshot.url, snapshot.cursors, snapshot.page.revision, change);
      }}
    />
  );
}
