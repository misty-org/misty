import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { GitBranch, Plug, Plus, RefreshCw, ScrollText } from "lucide-react";
import {
  ChoiceGroup,
  CollectionFilterMenu,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  MenuItem,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  SearchField,
  Separator,
  Text,
  type CollectionFilterGroup,
  type FramedPageColumn,
} from "@misty-ui/desktop";
import { AddSkillDialog } from "./AddSkillDialog";
import { ExtensionDetailDialog } from "./ExtensionDetailDialog";
import { ExtensionInspector } from "./ExtensionInspector";
import { ExtensionReposDialog } from "./ExtensionReposDialog";
import { ExtensionRow } from "./ExtensionRow";
import {
  visibleExtensions,
  type ExtensionHub,
  type HubTab,
  type UnifiedExtensionItem,
} from "./extensionItems";
import { extensionViews, type ExtensionView } from "./hubParts";
import { SkillChangeReviewDialog, SkillGovernanceTrigger } from "./SkillStoreExtras";
import { loadAllPendingSkillChanges, readPendingSkillChanges } from "./skillStore";

type KindFilter = "all" | "skill" | "mcp";

/** The skills and MCP servers of one computer. */
export function ExtensionsPage({
  hub,
  view,
  onView,
  line,
  loading = false,
  readOnly = false,
  devicePicker,
  onInspectorChange,
  onAddMcpServer,
  servers,
}: {
  hub: ExtensionHub;
  view: ExtensionView;
  onView(view: ExtensionView): void;
  /** Why another computer can't be asked now. */
  line?: string;
  /** Nothing is known of that computer yet. */
  loading?: boolean;
  readOnly?: boolean;
  /** Computer switcher shown when multiple computers exist. */
  devicePicker?: ReactNode;
  /** Mounts the docked right-hand inspector inside FramedPage's end column. */
  onInspectorChange?: (column: FramedPageColumn | null) => void;
  /** Trigger to open the Add MCP server dialog from the toolbar on the MCP servers tab. */
  onAddMcpServer?: () => void;
  /** The list of the MCP servers the agents' own files set up. */
  servers: ReactNode;
}) {
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState<KindFilter>("all");
  const [addSkillOpen, setAddSkillOpen] = useState(false);
  const [reposOpen, setReposOpen] = useState(false);
  const [reviewQueueOpen, setReviewQueueOpen] = useState(false);
  const [pendingCount, setPendingCount] = useState(() => readPendingSkillChanges().length);
  const [selectedId, setSelectedId] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const sync = () => {
      void loadAllPendingSkillChanges().then((all) => {
        if (active) setPendingCount(all.length);
      });
    };
    sync();
    const timer = window.setInterval(sync, 5000);
    window.addEventListener("misty:skill-pending-changed", sync);
    return () => {
      active = false;
      window.clearInterval(timer);
      window.removeEventListener("misty:skill-pending-changed", sync);
    };
  }, []);

  const listed = view !== "servers";
  const selected = selectedId ? hub.items.find((item) => item.id === selectedId) : undefined;
  const canManageSkills = Boolean(
    !readOnly && hub.createSkill && hub.importLocalSkills && hub.importNpxSkills,
  );

  // The hub is a new object on every render, and putting the inspector up renders again, so what it
  // does is read from here and only what it shows puts it up anew.
  const latestHub = useRef(hub);
  useLayoutEffect(() => {
    latestHub.current = hub;
  });
  const { bots, busyId, readSkillContent } = hub;
  const canSetSkillBots = Boolean(hub.setSkillBots);

  // Sync docked right-hand inspector with FramedPage's end column.
  useEffect(() => {
    if (!onInspectorChange) return;
    if (!listed || !selected) {
      onInspectorChange(null);
      return;
    }
    onInspectorChange({
      id: "extension-inspector",
      label: "Resize extension details",
      width: 348,
      minWidth: 280,
      maxWidth: 460,
      narrow: "cover",
      content: (
        <ExtensionInspector
          item={selected}
          bots={bots}
          busy={busyId === selected.id}
          readOnly={readOnly}
          onClose={() => setSelectedId(null)}
          onToggleEngine={(engineId, enabled) =>
            latestHub.current.toggleEngine(selected.id, engineId, enabled)
          }
          onToggleBot={(botId, enabled) => latestHub.current.toggleBot(selected.id, botId, enabled)}
          onSetSkillBots={
            canSetSkillBots
              ? (next) => latestHub.current.setSkillBots?.(selected.id, next)
              : undefined
          }
          onReadContent={readSkillContent}
        />
      ),
    });
  }, [
    bots,
    busyId,
    canSetSkillBots,
    listed,
    onInspectorChange,
    readOnly,
    readSkillContent,
    selected,
  ]);

  useEffect(() => () => onInspectorChange?.(null), [onInspectorChange]);

  const filterGroups = useMemo<CollectionFilterGroup[]>(
    () => [
      {
        label: "Kind",
        defaultValue: "all",
        value: kindFilter,
        options: [
          { value: "all", label: "All kinds" },
          { value: "skill", label: "Skills" },
          { value: "mcp", label: "MCP servers" },
        ],
        onChange: (next) => setKindFilter(next as KindFilter),
      },
    ],
    [kindFilter],
  );

  return (
    <>
      <FramedBar
        aria-label="Extensions"
        start={
          <ChoiceGroup<ExtensionView>
            label="Extension views"
            track="bare"
            value={view}
            onChange={onView}
            options={extensionViews}
          />
        }
      >
        {devicePicker}
        {listed ? (
          <>
            <SearchField
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Search"
              containerClassName="w-36 sm:w-48"
            />
            <CollectionFilterMenu
              label="Filter extensions"
              groups={filterGroups}
              active={kindFilter !== "all"}
              onReset={() => setKindFilter("all")}
            />
            {!readOnly ? (
              <SkillGovernanceTrigger
                pendingCount={pendingCount}
                onOpenQueue={() => setReviewQueueOpen(true)}
              />
            ) : null}
            {!readOnly ? (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <IconButton label="Add extension">
                    <Plus />
                  </IconButton>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {canManageSkills ? (
                    <MenuItem
                      icon={ScrollText}
                      label="Add skill"
                      onSelect={() => setAddSkillOpen(true)}
                    />
                  ) : null}
                  <MenuItem
                    icon={GitBranch}
                    label="Add GitHub repo"
                    onSelect={() => setReposOpen(true)}
                  />
                  {onAddMcpServer ? (
                    <MenuItem
                      icon={Plug}
                      label="Add MCP server"
                      onSelect={() => {
                        onView("servers");
                        onAddMcpServer();
                      }}
                    />
                  ) : null}
                </DropdownMenuContent>
              </DropdownMenu>
            ) : null}
          </>
        ) : onAddMcpServer && !readOnly ? (
          <IconButton label="Add MCP server" onClick={onAddMcpServer}>
            <Plus />
          </IconButton>
        ) : null}
        <IconButton label="Refresh" onClick={() => void hub.refresh()}>
          <RefreshCw />
        </IconButton>
      </FramedBar>
      <Separator />
      {loading ? (
        <PaneLoading label="Extensions" />
      ) : line && !hub.items.length ? (
        <ErrorState
          title="Extensions couldn't load"
          line={line}
          action={{ label: "Try again", icon: RefreshCw, onClick: () => void hub.refresh() }}
        />
      ) : listed ? (
        <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto w-full max-w-4xl px-(--ui-page-inset) pt-5 pb-12">
            {line ? (
              <Text as="p" size="meta" tone="muted" wrap className="px-(--ui-row-inset) pb-3">
                {line}
              </Text>
            ) : null}
            <GroupedExtensionRows
              hub={hub}
              tab={view}
              query={query}
              kindFilter={kindFilter}
              readOnly={readOnly}
              selectedId={selectedId}
              onOpen={setSelectedId}
            />
          </div>
        </div>
      ) : (
        servers
      )}

      {reviewQueueOpen ? (
        <SkillChangeReviewDialog
          open={reviewQueueOpen}
          onClose={() => setReviewQueueOpen(false)}
          onApproveRepoUpdate={async (repoUrl) => {
            const scanned = await hub.scanRepo(repoUrl);
            if (scanned.verdict === "blocked") {
              throw new Error(`Repository ${repoUrl} was blocked by the security scan.`);
            }
            await hub.addRepo(scanned);
          }}
          onChanged={() => {
            void loadAllPendingSkillChanges().then((all) => setPendingCount(all.length));
            void hub.refresh();
          }}
        />
      ) : null}

      {addSkillOpen && canManageSkills ? (
        <AddSkillDialog
          onImportLocal={hub.importLocalSkills!}
          onImportNpx={hub.importNpxSkills!}
          onCreateSkill={hub.createSkill!}
          onClose={() => setAddSkillOpen(false)}
        />
      ) : null}

      {reposOpen && !readOnly ? (
        <ExtensionReposDialog hub={hub} onClose={() => setReposOpen(false)} />
      ) : null}

      {!onInspectorChange && selected ? (
        <ExtensionDetailDialog
          item={selected}
          bots={hub.bots}
          busy={hub.busyId === selected.id}
          readOnly={readOnly}
          onClose={() => setSelectedId(null)}
          onToggleEngine={(engineId, enabled) => hub.toggleEngine(selected.id, engineId, enabled)}
          onToggleBot={(botId, enabled) => hub.toggleBot(selected.id, botId, enabled)}
          onSetSkillBots={
            hub.setSkillBots ? (bots) => hub.setSkillBots!(selected.id, bots) : undefined
          }
          onReadContent={hub.readSkillContent}
        />
      ) : null}
    </>
  );
}

interface ExtensionGroup {
  id: string;
  title: string;
  description?: string;
  items: UnifiedExtensionItem[];
}

function groupExtensions(items: readonly UnifiedExtensionItem[], tab: HubTab): ExtensionGroup[] {
  if (tab === "available") {
    const directory = items.filter((item) => item.id.startsWith("remote:"));
    const repos = items.filter((item) => !item.id.startsWith("remote:"));
    return [
      {
        id: "directory",
        title: "Official directory",
        description: "One-click remote MCP servers verified for Misty.",
        items: directory,
      },
      { id: "repos", title: "From repositories", items: repos },
    ].filter((group) => group.items.length > 0);
  }

  if (tab === "updates") {
    return items.length ? [{ id: "updates", title: "Updates available", items: [...items] }] : [];
  }

  const mcps: UnifiedExtensionItem[] = [];
  const managedAndRepoSkills: UnifiedExtensionItem[] = [];
  const projectSkills: UnifiedExtensionItem[] = [];
  const localSkills: UnifiedExtensionItem[] = [];
  const available: UnifiedExtensionItem[] = [];

  for (const item of items) {
    if (!item.installed) {
      available.push(item);
    } else if (item.kind === "mcp") {
      mcps.push(item);
    } else if (item.sourceKind === "project") {
      projectSkills.push(item);
    } else if (item.sourceKind === "local-cli") {
      localSkills.push(item);
    } else {
      managedAndRepoSkills.push(item);
    }
  }

  return [
    { id: "mcp", title: "MCP servers", items: mcps },
    { id: "managed-skills", title: "Managed skills", items: managedAndRepoSkills },
    { id: "project-skills", title: "Project skills", items: projectSkills },
    {
      id: "local-skills",
      title: "Local CLI skills",
      description:
        "Deduplicated across installed CLIs. Click any skill to toggle engines or inspect SKILL.md.",
      items: localSkills,
    },
    { id: "available", title: "Available", items: available },
  ].filter((group) => group.items.length > 0);
}

function GroupedExtensionRows({
  hub,
  tab,
  query,
  kindFilter,
  readOnly,
  selectedId,
  onOpen,
}: {
  hub: ExtensionHub;
  tab: HubTab;
  query: string;
  kindFilter: KindFilter;
  readOnly: boolean;
  selectedId: string | null;
  onOpen(id: string): void;
}) {
  const visible = useMemo(() => {
    const base = visibleExtensions(hub.items, tab, query);
    if (kindFilter === "all") return base;
    return base.filter((item) => item.kind === kindFilter);
  }, [hub.items, tab, query, kindFilter]);

  const groups = useMemo(() => groupExtensions(visible, tab), [visible, tab]);

  if (!groups.length) return <HubEmpty tab={tab} />;

  return (
    <RowGroupStack>
      {groups.map((group) => (
        <RowGroupSection
          key={group.id}
          title={group.title}
          count={group.items.length}
          description={group.description}
        >
          {group.items.map((item) => (
            <ExtensionRow
              key={item.id}
              item={item}
              busy={hub.busyId === item.id}
              readOnly={readOnly}
              selected={selectedId === item.id}
              onOpen={() => onOpen(item.id)}
            />
          ))}
        </RowGroupSection>
      ))}
    </RowGroupStack>
  );
}

function HubEmpty({ tab }: { tab: HubTab }) {
  if (tab === "updates") {
    return (
      <EmptyState
        title="Everything is up to date"
        line="All connected MCP servers and extension repos are current."
      />
    );
  }
  return (
    <EmptyState
      title={tab === "available" ? "No matching extensions" : "No extensions installed"}
      line="Add a skill or GitHub repo from the toolbar, or try clearing your search."
    />
  );
}
