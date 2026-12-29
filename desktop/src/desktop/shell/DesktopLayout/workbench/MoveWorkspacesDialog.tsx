import { useEffect, useMemo, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  OptionSelect,
  RowGroup,
  SettingsRow,
} from "@misty/ui";
import { loadSpaceTeams, useSpacesStore, useWindowSpace } from "@/features/spaces";
import {
  askedToMove,
  moveToSpaces,
  reposWithoutSpace,
  useMoveWorkspaces,
  withoutSpace,
} from "./move_workspaces";
import { useRepositoryRegistry } from "./repository_registry";
import { useWorkspaceCatalog } from "./workspaces/catalog";
import { useWorkspaceFolders } from "./workspaces/workspace_folder";

/** The Space each team is in, for the teams the person can see. */
function useTeamSpaces(spaceIds: string, wanted: boolean) {
  const [found, setFound] = useState<ReadonlyMap<string, string>>();
  useEffect(() => {
    if (!wanted) return;
    let current = true;
    void Promise.allSettled(spaceIds.split(" ").filter(Boolean).map(loadSpaceTeams)).then(
      (lists) =>
        current &&
        setFound(
          new Map(
            lists.flatMap((list) =>
              list.status === "fulfilled"
                ? list.value.map((team) => [team.id, team.space_id] as const)
                : [],
            ),
          ),
        ),
    );
    return () => {
      current = false;
    };
  }, [spaceIds, wanted]);
  return found;
}

/** Asks once which Space each workspace from before belongs in. Nothing moves until it is confirmed. */
export function MoveWorkspacesDialog({ account, scope }: { account: string; scope: string }) {
  const space = useWindowSpace();
  const spaces = useSpacesStore((state) => state.spaces);
  const { items } = useWorkspaceCatalog(scope);
  const repos = useRepositoryRegistry(scope);
  const folders = useWorkspaceFolders(scope);
  const waiting = useMemo(() => withoutSpace(items), [items]);
  const waitingRepos = useMemo(
    () => reposWithoutSpace(repos, waiting, folders),
    [repos, waiting, folders],
  );
  const opened = useMoveWorkspaces((state) => state.open);
  const asked = askedToMove.useEntry(account) ?? false;
  const open =
    Boolean(space) && (waiting.length > 0 || waitingRepos.length > 0) && (opened || !asked);
  const teams = useTeamSpaces(spaces.map((item) => item.id).join(" "), open && waiting.length > 0);
  const [picked, setPicked] = useState<ReadonlyMap<string, string>>(new Map());
  const [pickedRepos, setPickedRepos] = useState<ReadonlyMap<string, string>>(new Map());
  if (!space || !open || (waiting.length > 0 && !teams)) return null;
  const spaceOf = (id: string, team?: string) =>
    picked.get(id) ?? (team ? teams?.get(team) : undefined) ?? space.id;
  const repoSpaceOf = (id: string) => pickedRepos.get(id) ?? space.id;
  const close = () => {
    askedToMove.set(account, true);
    useMoveWorkspaces.setState({ open: false });
  };
  const options = spaces.map((item) => ({ value: item.id, label: item.name }));
  return (
    <Dialog open onOpenChange={(next) => !next && close()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Put your workspaces in a Space</DialogTitle>
          <DialogDescription>
            Work now shows one Space at a time. Your folders stay where they are.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <RowGroup>
            {waiting.map((item) => (
              <SettingsRow key={item.id} label={item.name}>
                <OptionSelect
                  aria-label={`Space for ${item.name}`}
                  value={spaceOf(item.id, item.projectId)}
                  options={options}
                  onValueChange={(next) => setPicked((now) => new Map(now).set(item.id, next))}
                />
              </SettingsRow>
            ))}
            {waitingRepos.map((repo) => (
              <SettingsRow key={repo.id} label={repo.name}>
                <OptionSelect
                  aria-label={`Space for ${repo.name}`}
                  value={repoSpaceOf(repo.id)}
                  options={options}
                  onValueChange={(next) => setPickedRepos((now) => new Map(now).set(repo.id, next))}
                />
              </SettingsRow>
            ))}
          </RowGroup>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={close}>
            Later
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              moveToSpaces(
                scope,
                new Map(waiting.map((item) => [item.id, spaceOf(item.id, item.projectId)])),
                space.id,
                new Map(waitingRepos.map((repo) => [repo.id, repoSpaceOf(repo.id)])),
              );
              close();
            }}
          >
            Move
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
