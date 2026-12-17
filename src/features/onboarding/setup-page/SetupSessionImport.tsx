import { History } from "lucide-react";
import { useRef, useState } from "react";
import { Button, RowGroupSection, Surface, Text } from "@misty/ui";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { ProjectSessionImport, useAgentAccountId } from "@/features/agents";
import {
  currentProfile,
  currentWindowId,
  spaceWindow,
  useProfileWindowStore,
  useSpaceWindowStore,
} from "@/features/app-windows";
import {
  useProjectListResource,
  useProjectRepositoryStore,
  useSpacesStore,
  type SpaceProject,
} from "@/features/spaces";
import { projectRemote } from "@/shared/lib/project_remote";
import { hasTauriInternals } from "@/shared/platform/tauri";

type Props = {
  ready: boolean;
  disabled: boolean;
  onOpenThread(route: string): void;
};

type Selected = {
  projectId: string;
  title: string;
  folder: string;
  remoteKey: string;
  current(): boolean;
};

export function SetupSessionImport(props: Props) {
  if (!props.ready || !hasTauriInternals()) return null;
  return <SetupSessionImportInner {...props} />;
}

function SetupSessionImportInner({ disabled, onOpenThread }: Props) {
  const account = useAgentAccountId();
  const profile = useProfileWindowStore((s) => s.profile.id);
  const windowId = useProfileWindowStore((s) => s.windowId);
  const windowSpaceId = useSpaceWindowStore((s) => s.identity.spaceId);
  const spacesState = useSpacesStore((s) => s);
  if (!account || !spacesState.snapshotReady || spacesState.referenceOnly) return null;
  const personalMatches = spacesState.spaces.filter(
    (space) => space.is_personal && space.owner_user_id === account,
  );
  if (personalMatches.length !== 1) return null;
  const personalSpace = personalMatches[0]!;
  if (windowSpaceId !== personalSpace.id) return null;
  return (
    <SetupPersonalSessions
      account={account}
      profile={profile}
      windowId={windowId}
      spaceId={personalSpace.id}
      disabled={disabled}
      onOpenThread={onOpenThread}
    />
  );
}

function SetupPersonalSessions({
  account,
  profile,
  windowId,
  spaceId,
  disabled,
  onOpenThread,
}: {
  account: string;
  profile: string;
  windowId: string;
  spaceId: string;
  disabled: boolean;
  onOpenThread(route: string): void;
}) {
  const [selected, setSelected] = useState<Selected>();
  const projectsResource = useProjectListResource(spaceId);
  const repoStore = useProjectRepositoryStore();
  const projects = (projectsResource.data ?? []) as SpaceProject[];
  const liveProjects = useRef(projects);
  liveProjects.current = projects;

  const ownedCheckout = repoStore.owns(account, spaceId, profile);
  const eligible = ownedCheckout
    ? projects
        .filter(
          (project) =>
            !project.archived_at &&
            project.space_id === spaceId &&
            project.owner_user_id === account &&
            !!repoStore.byProjectId[project.id] &&
            !!projectRemote(project.repository_url ?? ""),
        )
        .map((project) => ({
          project,
          folder: repoStore.byProjectId[project.id]!,
          remote: projectRemote(project.repository_url ?? "")!,
        }))
    : [];

  if (!eligible.length && !selected) return null;

  const openFor = (entry: (typeof eligible)[number]) => {
    const session = readAPISessionGeneration();
    const generation = repoStore.generation;
    const { project, folder, remote } = entry;
    const current = () => {
      const spaces = useSpacesStore.getState();
      const source = spaces.spaces.find((item) => item.id === spaceId);
      const found = liveProjects.current.filter((item) => item.id === project.id);
      const repos = useProjectRepositoryStore.getState();
      return (
        !!source &&
        spaces.snapshotReady &&
        !spaces.referenceOnly &&
        source.is_personal === true &&
        source.owner_user_id === account &&
        session === readAPISessionGeneration() &&
        readAPIAccountId() === account &&
        !isAPISignedOut() &&
        !isAPISessionTransitioning() &&
        currentProfile().id === profile &&
        currentWindowId() === windowId &&
        spaceWindow().spaceId === spaceId &&
        found.length === 1 &&
        found[0]!.space_id === spaceId &&
        !found[0]!.archived_at &&
        found[0]!.revision === project.revision &&
        found[0]!.repository_url === project.repository_url &&
        found[0]!.owner_user_id === project.owner_user_id &&
        repos.generation === generation &&
        repos.owns(account, spaceId, profile) &&
        repos.byProjectId[project.id] === folder
      );
    };
    setSelected({
      projectId: project.id,
      title: project.name,
      folder,
      remoteKey: remote.key,
      current,
    });
  };

  return (
    <>
      {eligible.length > 0 && (
        <RowGroupSection title="Sessions">
          <div className="grid min-w-0 gap-2">
            {eligible.map((entry) => (
              <Surface
                key={entry.project.id}
                tone="none"
                radius="lg"
                className="flex min-h-12 items-center gap-3 px-4 py-2"
              >
                <Text bare tone="muted" className="flex shrink-0">
                  <History aria-hidden="true" />
                </Text>
                <div className="grid min-w-0 flex-1">
                  <Text bare size="control" weight="medium" tone="bright" full>
                    {entry.project.name}
                  </Text>
                  <Text bare size="meta" tone="muted" full>
                    {entry.remote.host}
                  </Text>
                </div>
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={disabled}
                  onClick={() => openFor(entry)}
                >
                  Import sessions
                </Button>
              </Surface>
            ))}
          </div>
        </RowGroupSection>
      )}
      {selected && (
        <ProjectSessionImport
          access={{
            checkout: {
              account,
              profile,
              windowId,
              spaceId,
              folder: selected.folder,
              remoteKey: selected.remoteKey,
            },
            name: selected.title,
            project: selected.projectId,
            current: selected.current,
          }}
          onOpenRoute={onOpenThread}
          close={() => setSelected(undefined)}
        />
      )}
    </>
  );
}
