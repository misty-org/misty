// Adapted from T3 ProjectsSettings and ProjectSettingsPanel (3230a8a3,
// MIT © 2026 T3 Tools Inc.). Reuse Space project settings and the exact
// same pins and checkout associations as the Workbench sidebar.
import { useState } from "react";
import { Plus, RefreshCw } from "lucide-react";
import { Button, OptionSelect, PaneLoading, Switch, Text } from "@misty/ui";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection as Section,
  type SettingsContentProps,
} from "@/features/settings";
import { useSpaceWindowStore } from "@/features/app-windows";
import {
  spaceTasksPath,
  useProjectListResource,
  useProjectRepositoryStore,
  useSpaceCan,
  useSpacesStore,
  useWindowSpace,
  type SpaceProject,
} from "@/features/spaces";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { navigationKey, useNavigationOwner } from "./shell_modes";
import { defaults, preferences } from "./workbench/preferences";
import { workspacePath, useWorkspaceCatalog } from "./workbench/workspaces/catalog";
import { useVerifiedFolder, useWorkspaceFolders } from "./workbench/workspaces/workspace_folder";
import { ProjectActions } from "./ProjectActions";

type Owner = {
  account: string;
  profile: string;
  spaceId: string;
  scope: string;
  open: SettingsContentProps["onOpenResource"];
};
type Selected = Owner & { project: SpaceProject };
type Checkout = { root: string; label: string; workspace?: string };

function CheckedFolder({ checkout, owner }: { checkout: Checkout; owner: Selected }) {
  const { account, profile, project, spaceId, open } = owner;
  const { folder, busy, refresh } = useVerifiedFolder(account, checkout.root);
  const id = checkout.workspace;
  const git = !busy && folder?.git;
  if (busy) return <PaneLoading label="Checking the linked checkout" />;
  if (!git)
    return (
      <Row
        label="Checkout unavailable"
        description="Choose a linked Git checkout you can access on this computer."
      >
        <Button variant="secondary" onClick={refresh}>
          Check again
        </Button>
      </Row>
    );
  return (
    <>
      <Row
        label={git.branch?.replace(/^refs\/heads\//, "") || "Detached HEAD"}
        description={
          <Text size="meta" tone="muted" wrap>
            {checkout.root}
          </Text>
        }
      >
        {id ? (
          <Button
            variant="secondary"
            disabled={!open}
            onClick={() => open?.(workspacePath(spaceId, id))}
          >
            Open workspace
          </Button>
        ) : (
          <Button
            variant="secondary"
            disabled={!open}
            onClick={() =>
              open?.(
                spaceTasksPath(
                  spaceId,
                  new URLSearchParams({ project: project.id, surface: "diffs" }),
                ),
              )
            }
          >
            View changes
          </Button>
        )}
      </Row>
      <ProjectActions
        account={account}
        profile={profile}
        spaceId={spaceId}
        projectId={project.id}
        root={checkout.root}
        onRevoked={refresh}
      />
    </>
  );
}

function Checkouts(owner: Selected) {
  const { project, scope } = owner;
  const path = useProjectRepositoryStore((state) =>
    Object.hasOwn(state.byProjectId, project.id) ? state.byProjectId[project.id] : undefined,
  );
  const workspaceFolders = useWorkspaceFolders(scope);
  const { items } = useWorkspaceCatalog(scope);
  const [selection, select] = useState<string>();
  const roots = new Map<string, Checkout>();
  if (path) roots.set(path, { root: path, label: "Project checkout" });
  for (const item of items) {
    if (item.archived || item.projectId !== project.id) continue;
    const root = workspaceFolders?.[item.id];
    if (!root || roots.get(root)?.workspace) continue;
    roots.set(root, { root, label: item.name, workspace: item.id });
  }
  const list = [...roots.values()];
  // Keep explicit selection by exact path, never by index. If a folder was
  // replaced, the user chooses again before the next set of actions is read.
  const chosen = selection === undefined ? list[0] : roots.get(selection);
  return (
    <>
      <Section title="Checkouts" description="Linked Git folders on this computer.">
        {list.length ? (
          <Row label="Checkout">
            <OptionSelect
              aria-label="Checkout"
              value={chosen ? String(list.indexOf(chosen)) : ""}
              options={[
                ...(!chosen ? [{ value: "", label: "Choose a checkout", disabled: true }] : []),
                ...list.map((item, i) => ({ value: String(i), label: item.label })),
              ]}
              onValueChange={(value) => select(list[Number(value)]?.root)}
            />
          </Row>
        ) : (
          <Row
            label="No linked checkout"
            description="Link a repository in project settings or choose a checkout in Workbench."
          >
            {null}
          </Row>
        )}
      </Section>
      {chosen && <CheckedFolder key={chosen.root} checkout={chosen} owner={owner} />}
    </>
  );
}

function ProjectDetail(owner: Selected) {
  const { project, open, scope, spaceId } = owner;
  const id = "project:" + project.id;
  const pinned = preferences.useEntry(scope)?.pinned.includes(id) ?? false;
  const manage = project.can_manage;
  return (
    <Section title="Project details">
      <Row
        label={project.name}
        description={
          manage
            ? "Edit the name, icon, repository and member access."
            : "View tasks and project details."
        }
      >
        <Button
          variant="secondary"
          disabled={!open}
          onClick={() =>
            open?.(
              spaceTasksPath(
                spaceId,
                new URLSearchParams({
                  project: project.id,
                  surface: manage ? "settings" : "tasks",
                }),
              ),
            )
          }
        >
          {manage ? "Project settings" : "Open project"}
        </Button>
      </Row>
      <Row
        label="Pin in Workbench"
        description="Keep this project at the top of the sidebar in this window."
      >
        <Switch
          aria-label="Pin in Workbench"
          checked={pinned}
          onCheckedChange={(on) => {
            preferences.set(scope, (previous = defaults) => {
              const other = previous.pinned.filter((row) => row !== id);
              return { ...previous, pinned: on ? [...other, id] : other };
            });
          }}
        />
      </Row>
    </Section>
  );
}

function ScopedProjects(owner: Owner) {
  const { spaceId, open, scope } = owner;
  const { data, reload, error } = useProjectListResource(spaceId);
  const create = useSpaceCan(spaceId, "projects.create");
  const pins = preferences.useEntry(scope)?.pinned ?? [];
  const [selection, select] = useState<string>();
  const projects = (data ?? [])
    .filter((item) => item.space_id === spaceId && !item.archived_at)
    .sort(
      (a, b) => Number(pins.includes("project:" + b.id)) - Number(pins.includes("project:" + a.id)),
    );
  const selected =
    projects.find((project) => project.id === selection) ??
    (selection === undefined && projects.length === 1 ? projects[0] : undefined);
  if (error)
    return (
      <Row label="Couldn’t load projects">
        <Button variant="secondary" onClick={() => void reload({ force: true })}>
          Retry
        </Button>
      </Row>
    );
  if (!data) return <PaneLoading label="Loading projects" />;
  return (
    <>
      <Section
        title="Project"
        description="Choose a project in this Space to manage its settings and local actions."
        action={{
          label: "Refresh projects",
          icon: RefreshCw,
          onSelect: () => void reload({ force: true }),
        }}
      >
        {projects.length ? (
          <Row label="Project">
            <OptionSelect
              aria-label="Project"
              options={[
                { value: "", label: "Choose a project" },
                ...projects.map((item) => ({
                  value: item.id,
                  label: item.name + " (" + item.key + ")",
                })),
              ]}
              value={selected?.id ?? ""}
              onValueChange={select}
            />
          </Row>
        ) : (
          <Row label="No projects in this Space">{null}</Row>
        )}
        {create && open && (
          <Row label="New project">
            <Button
              variant="secondary"
              icon={Plus}
              onClick={() =>
                open(spaceTasksPath(spaceId, new URLSearchParams({ newProject: "1" })))
              }
            >
              Add project
            </Button>
          </Row>
        )}
      </Section>
      {selected && <ProjectDetail key={"details:" + selected.id} {...owner} project={selected} />}
      {selected && hasTauriInternals() && (
        <Checkouts key={"folders:" + selected.id} {...owner} project={selected} />
      )}
    </>
  );
}

export function ProjectsSection({ onOpenResource }: SettingsContentProps) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((state) => state.identity.spaceId);
  const ready = useSpacesStore((state) => state.snapshotReady && !state.referenceOnly);
  const space = useWindowSpace();
  const generation = useProjectRepositoryStore((state) =>
    id && state.owns(account, id, profile) ? state.generation : undefined,
  );
  if (
    !account ||
    !profile ||
    !windowId ||
    !id ||
    !ready ||
    space?.id !== id ||
    (space.is_personal && space.owner_user_id !== account) ||
    !generation
  )
    return (
      <Row label="Choose a Space" description="Open an available Space to manage its projects.">
        {null}
      </Row>
    );
  const scope = navigationKey(account, profile, windowId, id);
  return (
    <ScopedProjects
      key={JSON.stringify([scope, generation])}
      scope={scope}
      account={account}
      profile={profile}
      spaceId={id}
      open={onOpenResource}
    />
  );
}
