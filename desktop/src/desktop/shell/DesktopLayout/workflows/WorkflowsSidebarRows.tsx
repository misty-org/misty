import {
  Copy,
  Folder as FolderIcon,
  FolderInput,
  Pause,
  Pencil,
  Play,
  Plus,
  Share2,
  Trash2,
  UploadCloud,
  Workflow as WorkflowIcon,
} from "lucide-react";
import {
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavGroupHeading,
  NavList,
  Text,
  type WorkbenchRow,
} from "@misty/ui";
import type { SpaceProject, SpaceProjectWorkflow } from "@misty/work/tasks/project_types";
import { tasksAPI } from "@/features/spaces";
import { WorkRowItem } from "@/features/work/WorkSidebarList";
import {
  openSharedProjectWorkflow,
  pushWorkflowToShared,
  shareWorkflowToProject,
  type SharedWorkflowLink,
} from "./shared_workflows";
import { atText } from "./run_words";
import {
  duplicateWorkflow,
  moveWorkflow,
  newWorkflow,
  pauseWorkflow,
  runNow,
} from "./workflow_actions";
import { askHost, type AccountRow, type Folder, type SecretRow, type ServiceRow, type WorkflowRow } from "./workflow_host";
import type { WorkflowPlace, WorkflowView } from "./workflow_paths";

export type NamingState = { kind: "workflow" | "folder"; id?: string; name: string };

type ConfirmDeleteFn = (opts: {
  title: string;
  what: string;
  onConfirm: () => Promise<void>;
}) => Promise<void> | void;

export function buildWorkflowRow(
  each: WorkflowRow,
  ctx: {
    account: string;
    spaceId?: string;
    activeSpaceProjects: readonly SpaceProject[];
    folders: readonly Folder[];
    sharedLinks: Record<string, SharedWorkflowLink>;
    services?: readonly ServiceRow[];
    place?: WorkflowPlace;
    go(view: WorkflowView, id?: string): void;
    setNaming(next: NamingState): void;
    confirm: ConfirmDeleteFn;
    reloadProjectWorkflows(): Promise<void>;
  },
): WorkbenchRow {
  const sharedLink = ctx.sharedLinks[each.id];
  return {
    id: each.id,
    title: each.name,
    icon: <WorkflowIcon />,
    detail: each.nextRunAt ? `runs ${atText(each.nextRunAt)}` : undefined,
    current: ctx.place?.view === "workflow" && ctx.place.id === each.id,
    trailingBadge: each.live ? (
      <Text as="span" bare size="micro" tone="muted" className="shrink-0">
        {each.paused ? "Paused" : "Live"}
      </Text>
    ) : undefined,
    onOpen: () => ctx.go("workflow", each.id),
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
          onSelect={() => ctx.setNaming({ kind: "workflow", id: each.id, name: each.name })}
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
              void pushWorkflowToShared(ctx.account, each.id, sharedLink, ctx.services).then(
                () => void ctx.reloadProjectWorkflows(),
              )
            }
          />
        ) : null}
        {ctx.spaceId && ctx.activeSpaceProjects.length > 0 ? (
          <MenuSubmenu icon={Share2} label="Share to project">
            {ctx.activeSpaceProjects.map((project) => (
              <MenuItem
                key={project.id}
                label={project.name}
                onSelect={() =>
                  void shareWorkflowToProject(
                    ctx.account,
                    each.id,
                    ctx.spaceId!,
                    project.id,
                    ctx.services,
                  ).then(() => void ctx.reloadProjectWorkflows())
                }
              />
            ))}
          </MenuSubmenu>
        ) : null}
        {ctx.folders.length ? (
          <MenuSubmenu icon={FolderInput} label="Move to">
            <MenuItem
              label="No folder"
              disabled={!each.folderId}
              onSelect={() => void moveWorkflow(each.id, null)}
            />
            {ctx.folders.map((folder) => (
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
            void ctx.confirm({
              title: "Delete this workflow?",
              what: `${each.name}, its versions and its runs are deleted from this computer.`,
              onConfirm: async () => {
                await askHost("delete", { id: each.id });
                if (ctx.place?.id === each.id) ctx.go("chat");
              },
            })
          }
        />
      </>
    ),
  };
}

export function buildFolderRow(
  folder: Folder,
  ctx: {
    allWorkflows: readonly WorkflowRow[];
    fold(id: string): void;
    setNaming(next: NamingState): void;
    confirm: ConfirmDeleteFn;
  },
): WorkbenchRow {
  return {
    id: folder.id,
    title: folder.name,
    icon: <FolderIcon />,
    onOpen: () => ctx.fold(folder.id),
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
          onSelect={() => ctx.setNaming({ kind: "folder", id: folder.id, name: folder.name })}
        />
        <MenuSeparator />
        <MenuItem
          icon={Trash2}
          label="Delete"
          danger
          onSelect={() =>
            void ctx.confirm({
              title: "Delete this folder?",
              what: "The workflows in it stay, outside of any folder.",
              onConfirm: async () => {
                const inside = ctx.allWorkflows.filter((each) => each.folderId === folder.id);
                for (const each of inside) await moveWorkflow(each.id, null);
                await askHost("folder.delete", { id: folder.id });
              },
            })
          }
        />
      </>
    ),
  };
}

export function SharedSpaceWorkflows({
  spaceName,
  account,
  word,
  activeSpaceProjects,
  projectWorkflows,
  localSecrets,
  localAccounts,
  services,
  confirm,
  reloadProjectWorkflows,
}: {
  spaceName: string;
  account: string;
  word: string;
  activeSpaceProjects: readonly SpaceProject[];
  projectWorkflows: Record<string, readonly SpaceProjectWorkflow[]>;
  localSecrets?: readonly SecretRow[];
  localAccounts?: readonly AccountRow[];
  services?: readonly ServiceRow[];
  confirm: ConfirmDeleteFn;
  reloadProjectWorkflows(): Promise<void>;
}) {
  const hasAny = activeSpaceProjects.some(
    (project) => (projectWorkflows[project.id]?.length ?? 0) > 0,
  );
  if (!hasAny) return null;

  return (
    <div className="mt-2 flex flex-col gap-1">
      <NavGroupHeading
        name={`${spaceName} workflows`}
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
  );
}
