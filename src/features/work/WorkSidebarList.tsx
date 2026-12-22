import { Fragment, useState, type ReactNode } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  FoldChevron,
  IconButton,
  NavBranch,
  SplitHandle,
  SplitPane,
  SplitPanes,
  NavList,
  NavRow,
  NavRowLabel,
  NavRowCount,
  RowActions,
  RowTools,
  Text,
  cn,
  useTouch,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty/ui";

type GroupedRow = {
  parent: WorkbenchRow;
  children: WorkbenchRow[];
};

function groupRows(rows: readonly WorkbenchRow[]): GroupedRow[] {
  const groups: GroupedRow[] = [];
  for (const row of rows) {
    if (row.depth && groups.length) {
      groups[groups.length - 1]!.children.push(row);
    } else {
      groups.push({ parent: row, children: [] });
    }
  }
  return groups;
}

function StatusMark({ dot }: { dot: WorkbenchRow["statusDot"] }) {
  if (!dot || dot === "idle") return null;
  return (
    <span
      data-status-dot={dot}
      aria-label={dot}
      className={cn(
        "size-1.5 shrink-0 rounded-full",
        dot === "running" && "bg-tone-green",
        dot === "waiting" && "bg-tone-amber",
        dot === "done" && "bg-tone-blue",
      )}
    />
  );
}

function WorkRowItem({
  row,
  nested = false,
  fold,
}: {
  row: WorkbenchRow;
  nested?: boolean;
  fold?: WorkbenchRow["foldable"];
}) {
  const touch = useTouch();
  const [menuOpen, setMenuOpen] = useState(false);

  if (row.content) {
    return <div data-workbench-row="">{row.content}</div>;
  }

  const hasActiveFill = Boolean(row.current);
  const button = (
    <NavRow
      nested={nested}
      hover="fill"
      current={row.current}
      className={cn(
        "min-w-0 bg-transparent hover:bg-transparent focus-visible:bg-transparent",
        "flex-1 justify-start gap-2",
        nested ? "ms-0 px-2" : "px-1.5",
      )}
      onClick={row.onOpen}
      aria-description={row.count !== undefined ? String(row.count) : undefined}
      aria-label={row.detail ? `${row.title}, ${row.detail}` : row.title}
    >
      {!nested && row.icon ? (
        <span className="flex shrink-0 items-center justify-center">{row.icon}</span>
      ) : null}
      <NavRowLabel
        bright={row.current}
        className={cn(
          "min-w-0 group-hover/nav-row:text-inherit",
          "truncate",
          nested && "text-meta",
        )}
      >
        {row.title}
      </NavRowLabel>
      {row.count !== undefined && (
        <span className="inline-flex shrink-0 text-[var(--workspace-tab-muted)]">
          <NavRowCount count={row.count} />
        </span>
      )}
      <StatusMark dot={row.statusDot} />
    </NavRow>
  );

  const wrapped = (
    <div
      className={cn(
        "group/row relative flex min-w-0 items-center rounded-md transition-colors",
        nested && "ms-4.5",
        hasActiveFill
          ? "bg-row-active text-[var(--workspace-tab-text)]"
          : "hover:bg-row-hover hover:text-[var(--workspace-tab-text)]",
      )}
      data-workbench-row=""
    >
      {button}
      {row.trailingBadge}
      {row.actions ? (
        <div className={cn("flex shrink-0 items-center justify-end pr-1", !touch && "w-7")}>
          <RowTools reveal={menuOpen ? "always" : "hover"}>
            <RowActions
              label={`${row.title} actions`}
              onOpenChange={setMenuOpen}
              className={menuOpen ? "opacity-100" : undefined}
            >
              {row.actions}
            </RowActions>
          </RowTools>
        </div>
      ) : null}
      {fold && (
        <button
          type="button"
          aria-label={(fold.open ? "Collapse " : "Expand ") + row.title}
          aria-expanded={fold.open}
          onClick={fold.onToggle}
          className="flex size-6 shrink-0 items-center justify-center rounded text-[var(--workspace-tab-muted)] opacity-60 hover:text-[var(--workspace-tab-text)] hover:opacity-100 focus-visible:opacity-100 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--color-ring)]"
        >
          <FoldChevron open={fold.open} />
        </button>
      )}
    </div>
  );

  if (!row.actions) return wrapped;
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>{wrapped}</ContextMenuTrigger>
      <ContextMenuContent width="sm" aria-label={`${row.title} actions`}>
        {row.actions()}
      </ContextMenuContent>
    </ContextMenu>
  );
}

function WorkSidebarSection({
  section,
  count,
  checklist,
  bar,
  onMoveUp,
  onMoveDown,
}: {
  section: WorkbenchSection;
  count?: number;
  checklist?: ReactNode;
  bar?: boolean;
  onMoveUp?(): void;
  onMoveDown?(): void;
}) {
  const touch = useTouch();
  const groups = groupRows(section.rows);
  const [closed, setClosed] = useState<string[]>([]);
  return (
    <section
      aria-label={section.title}
      data-sidebar-section={section.id}
      className="flex h-full min-h-0 flex-col"
    >
      <div
        className={cn(
          "group/section flex shrink-0 items-center justify-between gap-1 px-1.5",
          bar ? "h-(--ui-header)" : "min-h-7",
        )}
      >
        <Text
          as="h2"
          aria-label={`${section.title} ${count ?? groups.length}`}
          size="caption"
          tone="muted"
          weight="medium"
          className="flex min-w-0 items-center gap-1.5 opacity-70"
        >
          <span className="truncate">{section.title}</span>
          <NavRowCount count={count ?? groups.length} />
        </Text>
        <div className="flex items-center gap-0.5 opacity-70">
          {onMoveUp ? (
            <IconButton
              label={`Move ${section.title} up`}
              size={touch ? "md" : "sm"}
              className={
                touch
                  ? undefined
                  : "opacity-0 transition-opacity group-hover/section:opacity-100 focus-visible:opacity-100"
              }
              onClick={onMoveUp}
            >
              <ArrowUp className="h-3.5 w-3.5" />
            </IconButton>
          ) : null}
          {onMoveDown ? (
            <IconButton
              label={`Move ${section.title} down`}
              size={touch ? "md" : "sm"}
              className={
                touch
                  ? undefined
                  : "opacity-0 transition-opacity group-hover/section:opacity-100 focus-visible:opacity-100"
              }
              onClick={onMoveDown}
            >
              <ArrowDown className="h-3.5 w-3.5" />
            </IconButton>
          ) : null}
          {section.tools ? <RowTools reveal="always">{section.tools}</RowTools> : null}
        </div>
      </div>
      <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain">
        {checklist}
        {section.notice}
        {groups.length ? (
          <NavList>
            {groups.map(({ parent, children }) => (
              <div key={parent.id} className="flex flex-col">
                <WorkRowItem
                  row={parent}
                  fold={
                    children.length
                      ? {
                          open: !closed.includes(parent.id),
                          onToggle: () => setClosed((ids) => toggleSection(ids, parent.id)),
                        }
                      : undefined
                  }
                />
                {children.length && !closed.includes(parent.id) ? (
                  <NavBranch under="glyph" className="[--branch-x:0.65rem]">
                    {children.map((child) => (
                      <WorkRowItem key={child.id} row={child} nested />
                    ))}
                  </NavBranch>
                ) : null}
              </div>
            ))}
          </NavList>
        ) : section.empty ? (
          typeof section.empty === "string" ? (
            <Text size="caption" tone="muted" className="px-2 py-1" wrap>
              {section.empty}
            </Text>
          ) : (
            section.empty
          )
        ) : null}
      </div>
    </section>
  );
}

function toggleSection(collapsed: readonly string[], id: string): string[] {
  return collapsed.includes(id) ? collapsed.filter((value) => value !== id) : [...collapsed, id];
}

export type WorkSidebarSectionId = "workspaces" | "activity" | "bots";

export const DEFAULT_WORK_SIDEBAR_ORDER: readonly WorkSidebarSectionId[] = [
  "workspaces",
  "activity",
  "bots",
];

const SIDEBAR_ORDER_KEY = "misty.work.sidebar-order.v1";

export function loadWorkSidebarOrder(): WorkSidebarSectionId[] {
  if (typeof window === "undefined") return [...DEFAULT_WORK_SIDEBAR_ORDER];
  try {
    const raw = window.localStorage.getItem(SIDEBAR_ORDER_KEY);
    if (!raw) return [...DEFAULT_WORK_SIDEBAR_ORDER];
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return [...DEFAULT_WORK_SIDEBAR_ORDER];
    const valid: WorkSidebarSectionId[] = [];
    for (const item of parsed) {
      if (
        (item === "workspaces" || item === "activity" || item === "bots") &&
        !valid.includes(item)
      ) {
        valid.push(item);
      }
    }
    for (const fallback of DEFAULT_WORK_SIDEBAR_ORDER) {
      if (!valid.includes(fallback)) valid.push(fallback);
    }
    return valid;
  } catch {
    return [...DEFAULT_WORK_SIDEBAR_ORDER];
  }
}

export function saveWorkSidebarOrder(order: readonly WorkSidebarSectionId[]): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(SIDEBAR_ORDER_KEY, JSON.stringify(order));
  } catch {
    // Ignore storage quota errors in private contexts.
  }
}

function swapOrder(
  order: readonly WorkSidebarSectionId[],
  index: number,
  delta: -1 | 1,
): WorkSidebarSectionId[] {
  const nextIndex = index + delta;
  if (nextIndex < 0 || nextIndex >= order.length) return [...order];
  const next = [...order];
  const current = next[index]!;
  next[index] = next[nextIndex]!;
  next[nextIndex] = current;
  return next;
}

export function WorkSidebarList({
  workspaces,
  activity,
  bots,
  activityCount,
  checklist,
}: {
  workspaces: WorkbenchSection;
  activity: WorkbenchSection;
  bots?: WorkbenchSection;
  activityCount: number;
  checklist?: ReactNode;
}) {
  const touch = useTouch();
  // Touch rows are taller, so leave room for the three Activity groups.
  const sizes = touch
    ? { workspaces: 35, activity: 47, bots: 18 }
    : { workspaces: 46, activity: 27, bots: 27 };
  const resolvedActivity = activity;
  const resolvedCount = activityCount;
  const [order, setOrder] = useState<WorkSidebarSectionId[]>(() => loadWorkSidebarOrder());

  const visibleIds = order.filter((id) => (id === "bots" ? Boolean(bots) : true));
  const sectionMap: Record<WorkSidebarSectionId, { section: WorkbenchSection; count?: number }> = {
    workspaces: { section: workspaces },
    activity: { section: resolvedActivity, count: resolvedCount },
    bots: { section: bots ?? { id: "bots", title: "Bots", rows: [] } },
  };

  function move(id: WorkSidebarSectionId, delta: -1 | 1) {
    const idx = order.indexOf(id);
    if (idx === -1) return;
    const next = swapOrder(order, idx, delta);
    setOrder(next);
    saveWorkSidebarOrder(next);
  }

  return (
    <div data-slot="work-sidebar-list" className="min-h-0 flex-1 overflow-hidden px-2 pb-2">
      <SplitPanes
        direction="vertical"
        autoSaveId={visibleIds.length === 3 ? "misty-work-sidebar-v2" : "misty-work-sidebar"}
      >
        {visibleIds.map((id, index) => {
          const entry = sectionMap[id];
          const nextId = visibleIds[index + 1];
          const nextTitle = nextId ? sectionMap[nextId].section.title : "";
          const defaultSize = visibleIds.length === 3 ? sizes[id] : id === "workspaces" ? 65 : 35;
          return (
            <Fragment key={id}>
              <SplitPane
                defaultSize={defaultSize}
                minSize={15}
                className={cn(index > 0 && "pt-2", index < visibleIds.length - 1 && "pb-2")}
              >
                <WorkSidebarSection
                  bar={index === 0}
                  section={entry.section}
                  count={entry.count}
                  checklist={id === "workspaces" ? checklist : undefined}
                  onMoveUp={index > 0 ? () => move(id, -1) : undefined}
                  onMoveDown={index < visibleIds.length - 1 ? () => move(id, 1) : undefined}
                />
              </SplitPane>
              {nextId ? (
                <SplitHandle
                  direction="vertical"
                  label={`Resize ${entry.section.title} and ${nextTitle}`}
                  seam
                />
              ) : null}
            </Fragment>
          );
        })}
      </SplitPanes>
    </div>
  );
}
