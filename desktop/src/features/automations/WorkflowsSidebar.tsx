import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Database,
  FolderPlus,
  KeyRound,
  MoreHorizontal,
  Plus,
  ScrollText,
  Search,
  SquarePen,
  Upload,
  type LucideIcon,
} from "lucide-react";
import {
  Button,
  ButtonStack,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  ErrorState,
  FoldChevron,
  IconButton,
  MenuItem,
  NavBranch,
  NavList,
  NavRow,
  NavRowCount,
  NavRowLabel,
  OverflowFadeText,
  Pressable,
  RenameItemDialog,
  RowTools,
  SearchField,
  Text,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { openMigrationModal, SidebarMigrationCard } from "@features/account/migrations";
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@app/windows";
import type { SpaceProjectWorkflow } from "@misty/core/tasks/projectTypes";
import { tasksAPI, useWindowSpace } from "@features/spaces";
import { chatSectionClass, sidebarMarkSlotClass } from "@features/spaces/sidebar";
import { useActiveSpaceProjects } from "@features/build/linkedProjects";
import { useNavigationOwner } from "@app/shell/shellModes";
import { WorkRowItem } from "@features/agents/work/WorkSidebarList";
import { useSharedWorkflowLinks } from "./sharedWorkflows";
import { newWorkflow, renameWorkflow } from "./workflowActions";
import { askHost } from "./workflowHost";
import { useList } from "./workflowLists";
import { openPlace, workflowsPlace, type WorkflowView } from "./workflowPaths";
import {
  buildFolderRow,
  buildWorkflowRow,
  SharedSpaceWorkflows,
  type NamingState,
} from "./WorkflowsSidebarRows";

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

/** The sidebar of the Automations tab: matches Build and Tasks' quiet section rhythm. */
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
  const [finding, setFinding] = useState(false);
  const [search, setSearch] = useState("");
  const [workflowsOpen, setWorkflowsOpen] = useState(true);
  const [closed, setClosed] = useState<readonly string[]>([]);
  const [naming, setNaming] = useState<NamingState | null>(null);
  const { confirm, dialog } = useConfirmDelete();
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
  const allWorkflows = items?.workflows ?? [];
  const workflows = allWorkflows.filter(({ name }) => name.toLowerCase().includes(word));
  const fold = (id: string) =>
    setClosed((now) => (now.includes(id) ? now.filter((each) => each !== id) : [...now, id]));

  const toggleSearch = () => {
    setFinding((open) => {
      if (open) setSearch("");
      return !open;
    });
  };

  const rowCtx = {
    account,
    spaceId: space?.id,
    activeSpaceProjects,
    folders,
    sharedLinks,
    services,
    place,
    go,
    setNaming,
    confirm,
    reloadProjectWorkflows,
  };

  return (
    <div
      data-slot="workflows-sidebar"
      className="flex min-h-0 flex-1 flex-col gap-0.5 pt-(--ui-bar-inset)"
    >
      <div className="mx-2 flex h-(--ui-heading-height) shrink-0 items-center justify-between gap-1 px-(--ui-row-inset)">
        <Text as="h2" bare size="caption" tone="muted" weight="medium" className="opacity-70">
          Automations
        </Text>
        <div className="flex items-center opacity-70">
          <RowTools reveal="always">
            <IconButton label="Search workflows" onClick={toggleSearch}>
              <Search />
            </IconButton>
            <IconButton label="New workflow" onClick={() => void newWorkflow()}>
              <SquarePen />
            </IconButton>
          </RowTools>
        </div>
      </div>

      {finding ? (
        <div className="shrink-0 px-2 pb-1">
          <SearchField
            wide
            autoFocus
            aria-label="Search workflows"
            placeholder="Search workflows"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            onClear={() => {
              setSearch("");
              setFinding(false);
            }}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                setSearch("");
                setFinding(false);
              }
            }}
          />
        </div>
      ) : null}

      <nav
        aria-label="Automations"
        className="flex min-h-0 flex-1 flex-col gap-2 overflow-x-hidden overflow-y-auto px-2 pb-2 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
      >
        <div className={chatSectionClass}>
          {places.map(({ views, label, icon: Icon }) => {
            const current = views.some((view) => view === place?.view);
            return (
              <NavRow
                key={label}
                compact
                current={current}
                onClick={() => go(views[0])}
                className="gap-(--ui-row-gap)"
              >
                <span className={sidebarMarkSlotClass}>
                  <Icon aria-hidden="true" />
                </span>
                <NavRowLabel bright={current} className="min-w-0">
                  {label}
                </NavRowLabel>
              </NavRow>
            );
          })}
        </div>

        <section aria-label="Workflows" className="flex shrink-0 flex-col gap-0.5">
          <div className="group/section flex h-(--ui-heading-height) shrink-0 items-center justify-between gap-1 px-(--ui-row-inset)">
            <Text
              as="h2"
              bare
              aria-label={`Workflows ${allWorkflows.length}`}
              size="caption"
              tone="muted"
              weight="medium"
              className="flex min-w-0 flex-1 items-center self-stretch opacity-70"
            >
              <Pressable
                type="button"
                wash="text"
                aria-label={`${workflowsOpen ? "Collapse" : "Expand"} Workflows`}
                aria-expanded={workflowsOpen}
                className="flex min-w-0 flex-1 items-center gap-1.5 self-stretch text-left"
                onClick={() => setWorkflowsOpen((open) => !open)}
              >
                <OverflowFadeText>Workflows</OverflowFadeText>
                <NavRowCount count={allWorkflows.length} />
                <FoldChevron open={workflowsOpen} />
              </Pressable>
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
                      label="Import automations"
                      onSelect={() => openMigrationModal("automations")}
                    />
                  </DropdownMenuContent>
                </DropdownMenu>
                <IconButton label="New workflow" onClick={() => void newWorkflow()}>
                  <Plus />
                </IconButton>
              </RowTools>
            </div>
          </div>

          <div hidden={!workflowsOpen}>
            {problem && !items ? (
              <ErrorState
                inline
                title="Workflows couldn’t load"
                line={problem}
                explain
                action={{ label: "Try again", onClick: reload }}
              />
            ) : null}

            {items && !allWorkflows.length ? (
              <div className="flex flex-col gap-3 px-2 py-4">
                <Text size="meta" tone="muted" wrap>
                  Create a workflow or start a chat to automate recurring work.
                </Text>
                <ButtonStack>
                  <Button variant="secondary" icon={Plus} onClick={() => void newWorkflow()}>
                    New workflow
                  </Button>
                </ButtonStack>
              </div>
            ) : (
              <NavList>
                {folders.map((folder) => {
                  const inside = workflows.filter((each) => each.folderId === folder.id);
                  if (word && !inside.length) return null;
                  const open = Boolean(word) || !closed.includes(folder.id);
                  return (
                    <div key={folder.id} className="flex flex-col">
                      <WorkRowItem
                        row={buildFolderRow(folder, { allWorkflows, fold, setNaming, confirm })}
                        fold={{ open, onToggle: () => fold(folder.id) }}
                      />
                      {open && inside.length ? (
                        <NavBranch under="glyph">
                          {inside.map((each) => (
                            <WorkRowItem
                              key={each.id}
                              row={buildWorkflowRow(each, rowCtx)}
                              nested
                            />
                          ))}
                        </NavBranch>
                      ) : null}
                    </div>
                  );
                })}
                {workflows
                  .filter((each) => !folders.some((folder) => folder.id === each.folderId))
                  .map((each) => (
                    <WorkRowItem key={each.id} row={buildWorkflowRow(each, rowCtx)} />
                  ))}
              </NavList>
            )}

            {space ? (
              <SharedSpaceWorkflows
                spaceName={space.name}
                account={account}
                word={word}
                activeSpaceProjects={activeSpaceProjects}
                projectWorkflows={projectWorkflows}
                localSecrets={localSecrets}
                localAccounts={localAccounts}
                services={services}
                confirm={confirm}
                reloadProjectWorkflows={reloadProjectWorkflows}
              />
            ) : null}
          </div>
        </section>
      </nav>

      <SidebarMigrationCard surface="automations" />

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
