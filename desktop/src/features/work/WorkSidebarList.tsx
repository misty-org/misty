import { Fragment, useState, type ReactNode } from "react";
import {
  FoldChevron,
  NavBranch,
  SplitHandle,
  SplitPane,
  SplitPanes,
  NavList,
  NavRowLabel,
  NavRowCount,
  OverflowFadeText,
  Pressable,
  RowActions,
  RowItem,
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

export function WorkRowItem({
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

  return (
    <RowItem
      hover="row"
      tone="chrome"
      selected={hasActiveFill}
      className={cn("group/nav-row", nested && "ms-4.5")}
      data-workbench-row=""
    >
      <Pressable
        type="button"
        aria-current={row.current ? "page" : undefined}
        className="flex min-w-0 flex-1 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
        onClick={row.onOpen}
        aria-description={row.count !== undefined ? String(row.count) : undefined}
        aria-label={row.detail ? `${row.title}, ${row.detail}` : row.title}
      >
        {!nested && row.icon ? (
          <span className="flex shrink-0 items-center justify-center">{row.icon}</span>
        ) : null}
        <NavRowLabel
          bright={row.current}
          className={cn("min-w-0 group-hover/nav-row:text-inherit", nested && "text-meta")}
        >
          {row.title}
        </NavRowLabel>
        {row.count !== undefined && (
          <Text bare tone="chrome-muted" className="inline-flex shrink-0">
            <NavRowCount count={row.count} />
          </Text>
        )}
        <StatusMark dot={row.statusDot} />
      </Pressable>
      {row.trailingBadge}
      {row.actions ? (
        <div className={cn("relative flex shrink-0 items-center justify-end", !touch && "w-6")}>
          <RowTools reveal={menuOpen ? "always" : "hover"}>
            <RowActions
              label={`${row.title} actions`}
              width="sm"
              onOpenChange={setMenuOpen}
              className={menuOpen ? "opacity-100" : undefined}
            >
              {row.actions}
            </RowActions>
          </RowTools>
        </div>
      ) : null}
      {fold && (
        <Pressable
          wash="text"
          aria-label={(fold.open ? "Collapse " : "Expand ") + row.title}
          aria-expanded={fold.open}
          onClick={fold.onToggle}
          className="relative flex size-6 shrink-0 items-center justify-center rounded text-cream-muted hover:text-cream focus-visible:text-cream"
        >
          <FoldChevron open={fold.open} />
        </Pressable>
      )}
    </RowItem>
  );
}

function WorkSidebarSection({
  section,
  count,
  checklist,
}: {
  section: WorkbenchSection;
  count?: number;
  checklist?: ReactNode;
}) {
  const groups = groupRows(section.rows);
  const [closed, setClosed] = useState<string[]>([]);
  return (
    <section
      aria-label={section.title}
      data-sidebar-section={section.id}
      className="flex h-full min-h-0 flex-col gap-0.5"
    >
      <div className="group/section flex h-(--ui-heading-height) shrink-0 items-center justify-between gap-1 px-(--ui-row-inset)">
        <Text
          as="h2"
          bare
          aria-label={`${section.title} ${count ?? groups.length}`}
          size="caption"
          tone="muted"
          weight="medium"
          className="flex min-w-0 items-center gap-1.5 opacity-70"
        >
          <OverflowFadeText>{section.title}</OverflowFadeText>
          <NavRowCount count={count ?? groups.length} />
        </Text>
        {section.tools ? (
          <div className="flex items-center gap-0.5 opacity-70">
            <RowTools reveal="always">{section.tools}</RowTools>
          </div>
        ) : null}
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
                  <NavBranch under="glyph">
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

export function WorkSidebarList({
  workspaces,
  activity,
  bots,
  activityCount,
  checklist,
}: {
  workspaces?: WorkbenchSection;
  activity?: WorkbenchSection;
  bots?: WorkbenchSection;
  activityCount?: number;
  checklist?: ReactNode;
}) {
  const touch = useTouch();
  // Touch rows are taller, so leave room for the three Activity groups.
  const sizes = touch
    ? { workspaces: 35, activity: 47, bots: 18 }
    : { workspaces: 46, activity: 27, bots: 27 };

  const visibleIds = DEFAULT_WORK_SIDEBAR_ORDER.filter((id) => {
    if (id === "activity") return Boolean(activity);
    if (id === "bots") return Boolean(bots);
    return Boolean(workspaces);
  });
  const sectionMap: Record<WorkSidebarSectionId, { section: WorkbenchSection; count?: number }> = {
    workspaces: { section: workspaces ?? { id: "workspaces", title: "Workspaces", rows: [] } },
    activity: {
      section: activity ?? { id: "activity", title: "Activity", rows: [] },
      count: activityCount,
    },
    bots: { section: bots ?? { id: "bots", title: "Bots", rows: [] } },
  };
  const autoSaveId =
    visibleIds.length === 3
      ? "misty-work-sidebar-v2"
      : visibleIds.includes("bots")
        ? "misty-work-sidebar-wb"
        : "misty-work-sidebar";

  return (
    <div
      data-slot="work-sidebar-list"
      className="min-h-0 flex-1 overflow-hidden px-2 pt-(--ui-bar-inset) pb-2"
    >
      <SplitPanes direction="vertical" autoSaveId={autoSaveId}>
        {visibleIds.map((id, index) => {
          const entry = sectionMap[id];
          const nextId = visibleIds[index + 1];
          const nextTitle = nextId ? sectionMap[nextId].section.title : "";
          const defaultSize =
            visibleIds.length === 3
              ? sizes[id]
              : visibleIds.length === 2
                ? id === "workspaces"
                  ? 65
                  : 35
                : 100;
          return (
            <Fragment key={id}>
              <SplitPane
                defaultSize={defaultSize}
                minSize={15}
                className={cn(index > 0 && "pt-2", index < visibleIds.length - 1 && "pb-2")}
              >
                <WorkSidebarSection
                  section={entry.section}
                  count={entry.count}
                  checklist={id === "workspaces" ? checklist : undefined}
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
