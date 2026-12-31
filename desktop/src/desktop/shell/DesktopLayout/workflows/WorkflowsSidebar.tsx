import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Copy,
  Database,
  Folder as FolderIcon,
  FolderInput,
  FolderPlus,
  KeyRound,
  MoreHorizontal,
  Pause,
  Pencil,
  Play,
  Plus,
  ScrollText,
  Share2,
  SquarePen,
  Trash2,
  Upload,
  UploadCloud,
  Workflow as WorkflowIcon,
  type LucideIcon,
} from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  ErrorState,
  FileInput,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavBranch,
  NavGroupHeading,
  NavList,
  NavRow,
  NavRowLabel,
  RenameItemDialog,
  RowTools,
  SearchField,
  Text,
  useConfirmDelete,
  type WorkbenchRow,
} from "@misty/ui";
import { SidebarMigrationCard } from "@/features/migrations";
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@/features/app-windows";
import type { SpaceProjectWorkflow } from "@misty/work/tasks/project_types";
import { tasksAPI, useWindowSpace } from "@/features/spaces";
import { useActiveSpaceProjects } from "@/desktop/shell/DesktopLayout/build-page/linked_projects";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { WorkRowItem } from "@/features/work/WorkSidebarList";
import {
  openSharedProjectWorkflow,
  pushWorkflowToShared,
  shareWorkflowToProject,
  useSharedWorkflowLinks,
} from "./shared_workflows";
import { atText } from "./run_words";
import {
  duplicateWorkflow,
  importWorkflows,
  moveWorkflow,
  newWorkflow,
  pauseWorkflow,
  renameWorkflow,
  runNow,
} from "./workflow_actions";
import { askHost, type Folder, type WorkflowRow } from "./workflow_host";
import { useList } from "./workflow_lists";
import { openPlace, workflowsPlace, type WorkflowView } from "./workflow_paths";

const places = [
  { views: ["chat"], label: "New chat", icon: SquarePen },
  { views: ["tables", "files", "knowledge"], label: "Data", icon: Database },
  { views: ["accounts", "secrets"], label: "Accounts & secrets", icon: KeyRound },
  { views: ["logs"], label: "Logs", icon: ScrollText },
] as const satisfies readonly {
  /** What it holds, as tabs. It opens at the first. */
  views: readonly [WorkflowView, ...WorkflowView[]];
  label: string;
  icon: LucideIcon;
}[];

type Naming = { kind: "workflow" | "folder"; id?: string; name: string };

/** The sidebar of the Automations tab: its places, then every workflow in its folder. */
export function WorkflowsSidebar({ onOpen }: { onOpen?(view: WorkspaceView): void }) {
  const route = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route) ?? "";
  const { account } = useNavigationOwner();
  const space = useWindowSpace();
  const spaceProjects = useActiveSpaceProjects(space?.id);
  const activeSpaceProjects = useMemo(
    () => spaceProjects.filter((project) => !project.archived_at),
    [spaceProjects],
  );
  const { items, problem, reload } = useList("overview");
  const { items: services } = useList("services");
  const { items: localSecrets } = useList("secrets");
  const { items: localAccounts } = useList("accounts");
  const sharedLinks = useSharedWorkflowLinks(account);
  const [projectWorkflows, setProjectWorkflows] = useState<
    Record<string, readonly SpaceProjectWorkflow[]>
  >({});
  const [search, setSearch] = useState("");
  const [closed, setClosed] = useState<readonly string[]>([]);
  const [naming, setNaming] = useState<Naming | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const files = useRef<HTMLInputElement>(null);
  const place = route.startsWith("/automations") ? workflowsPlace(route) : undefined;
  const go = (view: WorkflowView, id?: string) => openPlace({ view, id }, onOpen);

  const reloadProjectWorkflows = useCallback(async () => {
    if (!space?.id || activeSpaceProjects.length === 0) {
      setProjectWorkflows({});
      return;
    }
    const entries = await Promise.all(
      activeSpaceProjects.map(async (project) => {
        try {
          const { workflows: list } = await tasksAPI.projectWorkflows(space.id, project.id);
          return [project.id, list] as const;
        } catch {
          return [project.id, [] as readonly SpaceProjectWorkflow[]] as const;
        }
      }),
    );
    setProjectWorkflows(Object.fromEntries(entries));
  }, [activeSpaceProjects, space?.id]);

  useEffect(() => {
    void reloadProjectWorkflows();
  }, [reloadProjectWorkflows]);

  const word = search.trim().toLowerCase();
  const folders = items?.folders ?? [];
  const workflows = (items?.workflows ?? []).filter(({ name }) =>
    name.toLowerCase().includes(word),
  );

  const workflowRow = (each: WorkflowRow): WorkbenchRow => {
    const sharedLink = sharedLinks[each.id];
    return {
      id: each.id,
      title: each.name,
      icon: <WorkflowIcon />,
      detail: each.nextRunAt ? `runs ${atText(each.nextRunAt)}` : undefined,
      current: place?.view === "workflow" && place.id === each.id,
      trailingBadge: each.live ? (
        <Text as="span" bare size="micro" tone="muted" className="shrink-0">
          {each.paused ? "Paused" : "Live"}
        </Text>
      ) : undefined,
      onOpen: () => go("workflow", each.id),
      actions: () => (
        <>
          {each.live ? (
            <>
              <MenuItem icon={Play} label="Run now" onSelect={() => void runNow(each.id)} />
              {each.paused || each.nextRunAt !== null || each.listens.length ? (
                <MenuItem
                  icon={each.paused ? Play : Pause}
                  label={each.paused ? "Resume" : "Pause"}
                  onSelect={() => void pauseWorkflow(each.id, !each.paused)}
                />
              ) : null}
              <MenuSeparator />
            </>
          ) : null}
          <MenuItem
            icon={Pencil}
            label="Rename"
            onSelect={() => setNaming({ kind: "workflow", id: each.id, name: each.name })}
          />
          <MenuItem
            icon={Copy}
            label="Duplicate"
            onSelect={() => void duplicateWorkflow(each.id)}
          />
          {sharedLink ? (
            <MenuItem
              icon={UploadCloud}
              label="Update shared workflow"
              onSelect={() =>
                void pushWorkflowToShared(account, each.id, sharedLink, services).then(
                  () => void reloadProjectWorkflows(),
                )
              }
            />
          ) : null}
          {space?.id && activeSpaceProjects.length > 0 ? (
            <MenuSubmenu icon={Share2} label="Share to project">
              {activeSpaceProjects.map((project) => (
                <MenuItem
                  key={project.id}
                  label={project.name}
                  onSelect={() =>
                    void shareWorkflowToProject(
                      account,
                      each.id,
                      space.id,
                      project.id,
                      services,
                    ).then(() => void reloadProjectWorkflows())
                  }
                />
              ))}
            </MenuSubmenu>
          ) : null}
          {folders.length ? (
            <MenuSubmenu icon={FolderInput} label="Move to">
              <MenuItem
                label="No folder"
                disabled={!each.folderId}
                onSelect={() => void moveWorkflow(each.id, null)}
              />
              {folders.map((folder) => (
                <MenuItem
                  key={folder.id}
                  label={folder.name}
                  disabled={each.folderId === folder.id}
                  onSelect={() => void moveWorkflow(each.id, folder.id)}
                />
              ))}
            </MenuSubmenu>
          ) : null}
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label="Delete"
            danger
            onSelect={() =>
              void confirm({
                title: "Delete this workflow?",
                what: `${each.name}, its versions and its runs are deleted from this computer.`,
                onConfirm: async () => {
                  await askHost("delete", { id: each.id });
                  if (place?.id === each.id) go("chat");
                },
              })
            }
          />
        </>
      ),
    };
  };

  const folderRow = (folder: Folder): WorkbenchRow => ({
    id: folder.id,
    title: folder.name,
    icon: <FolderIcon />,
    onOpen: () => fold(folder.id),
    actions: () => (
      <>
        <MenuItem
          icon={Plus}
          label="New workflow"
          onSelect={() => void newWorkflow({ name: "New workflow", folderId: folder.id })}
        />
        <MenuItem
          icon={Pencil}
          label="Rename"
          onSelect={() => setNaming({ kind: "folder", id: folder.id, name: folder.name })}
        />
        <MenuSeparator />
        <MenuItem
          icon={Trash2}
          label="Delete"
          danger
          onSelect={() =>
            void confirm({
              title: "Delete this folder?",
              what: "The workflows in it stay, outside of any folder.",
              onConfirm: async () => {
                const inside = (items?.workflows ?? []).filter(
                  (each) => each.folderId === folder.id,
                );
                for (const each of inside) await moveWorkflow(each.id, null);
                await askHost("folder.delete", { id: folder.id });
              },
            })
          }
        />
      </>
    ),
  });
  const fold = (id: string) =>
    setClosed((now) => (now.includes(id) ? now.filter((each) => each !== id) : [...now, id]));

  return (
    <div data-slot="workflows-sidebar" className="flex min-h-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1 flex-col gap-1.5 px-2 pt-(--ui-bar-inset) pb-2">
        <SearchField
          wide
          aria-label="Search workflows"
          placeholder="Search workflows"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
        <NavList>
          {places.map(({ views, label, icon: Icon }) => (
            <NavRow
              key={label}
              compact
              current={views.some((view) => view === place?.view)}
              onClick={() => go(views[0])}
            >
              <Icon aria-hidden="true" />
              <NavRowLabel className="flex-1">{label}</NavRowLabel>
            </NavRow>
          ))}
        </NavList>
        <section aria-label="Workflows" className="flex min-h-0 flex-1 flex-col gap-0.5">
          <div className="flex h-(--ui-heading-height) shrink-0 items-center justify-between gap-1 px-(--ui-row-inset)">
            <Text as="h2" bare size="caption" tone="muted" weight="medium" className="opacity-70">
              Workflows
            </Text>
            <div className="flex items-center opacity-70">
              <RowTools reveal="always">
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <IconButton label="More">
                      <MoreHorizontal />
                    </IconButton>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <MenuItem
                      icon={FolderPlus}
                      label="New folder"
                      onSelect={() => setNaming({ kind: "folder", name: "" })}
                    />
                    <MenuItem
                      icon={Upload}
                      label="Import workflows"
                      onSelect={() => files.current?.click()}
                    />
                  </DropdownMenuContent>
                </DropdownMenu>
                <IconButton label="New workflow" onClick={() => void newWorkflow()}>
                  <Plus />
                </IconButton>
              </RowTools>
            </div>
          </div>
          <div className="misty-scrollbar-rounded min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
            {problem && !items ? (
              <ErrorState
                inline
                title="Workflows couldn’t load"
                line={problem}
                explain
                action={{ label: "Try again", onClick: reload }}
              />
            ) : null}
            <NavList>
              {folders.map((folder) => {
                const inside = workflows.filter((each) => each.folderId === folder.id);
                if (word && !inside.length) return null;
                const open = Boolean(word) || !closed.includes(folder.id);
                return (
                  <div key={folder.id} className="flex flex-col">
                    <WorkRowItem
                      row={folderRow(folder)}
                      fold={{ open, onToggle: () => fold(folder.id) }}
                    />
                    {open && inside.length ? (
                      <NavBranch under="glyph">
                        {inside.map((each) => (
                          <WorkRowItem key={each.id} row={workflowRow(each)} nested />
                        ))}
                      </NavBranch>
                    ) : null}
                  </div>
                );
              })}
              {workflows
                .filter((each) => !folders.some((folder) => folder.id === each.folderId))
                .map((each) => (
                  <WorkRowItem key={each.id} row={workflowRow(each)} />
                ))}
            </NavList>
            {items && !items.workflows.length ? (
              <div className="px-2 py-1">
                <Button variant="primary" icon={Plus} onClick={() => void newWorkflow()}>
                  New workflow
                </Button>
              </div>
            ) : null}
            {space &&
            activeSpaceProjects.some(
              (project) => (projectWorkflows[project.id]?.length ?? 0) > 0,
            ) ? (
              <div className="mt-3 flex flex-col gap-1">
                <NavGroupHeading
                  name={`${space.name} workflows`}
                  className="px-(--ui-row-inset) opacity-70"
                />
                {activeSpaceProjects.map((project) => {
                  const list = (projectWorkflows[project.id] ?? []).filter(({ name }) =>
                    name.toLowerCase().includes(word),
                  );
                  if (!list.length) return null;
                  return (
                    <div key={project.id} className="flex flex-col">
                      <Text
                        as="span"
                        size="micro"
                        tone="muted"
                        className="px-(--ui-row-inset) pt-1 pb-0.5"
                      >
                        {project.name}
                      </Text>
                      <NavList>
                        {list.map((shared) => {
                          const row: WorkbenchRow = {
                            id: `shared-wf:${shared.id}`,
                            title: shared.name,
                            icon: <WorkflowIcon />,
                            onOpen: () =>
                              void openSharedProjectWorkflow(
                                account,
                                shared,
                                localSecrets ?? [],
                                localAccounts ?? [],
                                services,
                              ),
                            actions: shared.can_manage
                              ? () => (
                                  <MenuItem
                                    icon={Trash2}
                                    label="Remove from project"
                                    danger
                                    onSelect={() =>
                                      void confirm({
                                        title: "Remove shared workflow?",
                                        what: `“${shared.name}” will be removed from ${project.name}. Local copies on teammates’ computers stay intact.`,
                                        onConfirm: async () => {
                                          await tasksAPI.deleteProjectWorkflow(
                                            shared.space_id,
                                            shared.project_id,
                                            shared.id,
                                          );
                                          await reloadProjectWorkflows();
                                        },
                                      })
                                    }
                                  />
                                )
                              : undefined,
                          };
                          return <WorkRowItem key={shared.id} row={row} />;
                        })}
                      </NavList>
                    </div>
                  );
                })}
              </div>
            ) : null}
          </div>
        </section>
        <FileInput
          ref={files}
          multiple
          accept="application/json,.json"
          onChange={(event) => {
            void importWorkflows([...(event.target.files ?? [])]);
            event.target.value = "";
          }}
        />
        {dialog}
        {naming ? (
          <RenameItemDialog
            key={naming.id ?? "new"}
            title={
              naming.kind === "workflow"
                ? "Rename workflow"
                : naming.id
                  ? "Rename folder"
                  : "New folder"
            }
            initialName={naming.name}
            confirmLabel={naming.id ? undefined : "Create"}
            onClose={() => setNaming(null)}
            onConfirm={async (name) => {
              if (naming.kind === "folder") await askHost("folder.save", { id: naming.id, name });
              else await renameWorkflow(naming.id!, name);
            }}
          />
        ) : null}
      </div>
      <SidebarMigrationCard surface="automations" />
    </div>
  );
}
