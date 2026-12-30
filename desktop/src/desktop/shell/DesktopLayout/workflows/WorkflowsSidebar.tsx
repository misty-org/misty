import { useRef, useState } from "react";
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
  SquarePen,
  Trash2,
  Upload,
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
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@/features/app-windows";
import { WorkRowItem } from "@/features/work/WorkSidebarList";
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

/** The sidebar of the Automations page: its places, then every workflow in its folder. */
export function WorkflowsSidebar({ onOpen }: { onOpen(view: WorkspaceView): void }) {
  const route = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route) ?? "";
  const { items, problem, reload } = useList("overview");
  const [search, setSearch] = useState("");
  const [closed, setClosed] = useState<readonly string[]>([]);
  const [naming, setNaming] = useState<Naming | null>(null);
  const { confirm, dialog } = useConfirmDelete();
  const files = useRef<HTMLInputElement>(null);
  const place = route.startsWith("/automations") ? workflowsPlace(route) : undefined;
  const go = (view: WorkflowView, id?: string) => openPlace({ view, id }, onOpen);

  const word = search.trim().toLowerCase();
  const folders = items?.folders ?? [];
  const workflows = (items?.workflows ?? []).filter(({ name }) =>
    name.toLowerCase().includes(word),
  );

  const workflowRow = (each: WorkflowRow): WorkbenchRow => ({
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
        <MenuItem icon={Copy} label="Duplicate" onSelect={() => void duplicateWorkflow(each.id)} />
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
  });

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
    <div data-slot="workflows-sidebar" className="flex min-h-0 flex-1 flex-col gap-2 px-2 pt-2">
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
          <Text as="h2" size="caption" tone="muted" weight="medium">
            Workflows
          </Text>
          <RowTools>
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
  );
}
