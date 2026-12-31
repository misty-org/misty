import { useState, type ReactNode } from "react";
import {
  FoldChevron,
  NavBranch,
  NavList,
  NavRowEnd,
  NavRowFold,
  NavRowLabel,
  NavRowCount,
  OverflowFadeText,
  Pressable,
  RowActions,
  RowItem,
  RowTools,
  Text,
  cn,
  usePointerDrag,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty-ui/desktop";
import { createDeviceSetting } from "@/shared/lib/deviceSetting";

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
  const [menuOpen, setMenuOpen] = useState(false);
  const drag = usePointerDrag({
    id: row.id,
    label: row.title,
    scope: "sidebar-chat",
    carries: row.route ? { "workspace-place": row.route } : undefined,
  });

  if (row.content) {
    return <div data-workbench-row="">{row.content}</div>;
  }

  const hasActiveFill = Boolean(row.current);

  return (
    <RowItem
      hover="row"
      tone="chrome"
      selected={hasActiveFill}
      className={cn("group/nav-row", nested && "ms-6.5")}
      data-workbench-row=""
    >
      <Pressable
        type="button"
        aria-current={row.current ? "page" : undefined}
        className="flex min-w-0 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
        data-reorder-handle={row.route ? "" : undefined}
        onPointerDown={row.route ? drag : undefined}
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
      {fold && <NavRowFold name={row.title} open={fold.open} onToggle={fold.onToggle} />}
      <NavRowEnd>{row.trailingBadge}</NavRowEnd>
      {row.actions ? (
        <div className="relative flex w-6 shrink-0 items-center justify-end">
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
    </RowItem>
  );
}

/** The sections the person folded away, by ID. */
const useFoldedSections = createDeviceSetting<string[]>({
  scope: "shell.work-sidebar-folded.v1",
  defaults: [],
  normalize: (stored) =>
    Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : [],
});

function WorkSidebarSection({
  section,
  checklist,
  open,
  onToggle,
}: {
  section: WorkbenchSection;
  checklist?: ReactNode;
  open: boolean;
  onToggle(): void;
}) {
  const groups = groupRows(section.rows);
  const count = section.count === undefined ? groups.length : section.count;
  const [closed, setClosed] = useState<string[]>([]);
  return (
    <section
      aria-label={section.title}
      data-sidebar-section={section.id}
      className="flex shrink-0 flex-col gap-0.5"
    >
      <div
        data-sidebar-section-header=""
        className="group/section flex h-(--ui-heading-height) shrink-0 items-center justify-between gap-1 px-(--ui-row-inset)"
      >
        <Text
          as="h2"
          bare
          aria-label={count === null ? section.title : `${section.title} ${count}`}
          size="caption"
          tone="muted"
          weight="medium"
          className="flex min-w-0 flex-1 items-center self-stretch opacity-70"
        >
          <Pressable
            type="button"
            wash="text"
            aria-label={`${open ? "Collapse" : "Expand"} ${section.title}`}
            aria-expanded={open}
            className="flex min-w-0 flex-1 items-center gap-1.5 self-stretch text-left"
            onClick={onToggle}
          >
            <OverflowFadeText>{section.title}</OverflowFadeText>
            {count === null ? null : <NavRowCount count={count} />}
            <FoldChevron open={open} />
          </Pressable>
        </Text>
        {section.tools ? (
          <div className="flex items-center opacity-70">
            <RowTools reveal="always">{section.tools}</RowTools>
          </div>
        ) : null}
      </div>
      <div hidden={!open}>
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

type WorkSidebarSectionId = "workspaces" | "activity" | "bots";

const DEFAULT_WORK_SIDEBAR_ORDER: readonly WorkSidebarSectionId[] = [
  "workspaces",
  "activity",
  "bots",
];

export function WorkSidebarList({
  workspaces,
  activity,
  bots,
  checklist,
}: {
  workspaces?: WorkbenchSection;
  activity?: WorkbenchSection;
  bots?: WorkbenchSection;
  checklist?: ReactNode;
}) {
  const visibleIds = DEFAULT_WORK_SIDEBAR_ORDER.filter((id) => {
    if (id === "activity") return Boolean(activity);
    if (id === "bots") return Boolean(bots);
    return Boolean(workspaces);
  });
  const sectionMap: Record<WorkSidebarSectionId, WorkbenchSection> = {
    workspaces: workspaces ?? { id: "workspaces", title: "Workspaces", rows: [] },
    activity: activity ?? { id: "activity", title: "Activity", rows: [] },
    bots: bots ?? { id: "bots", title: "Bots", rows: [] },
  };
  const folded = useFoldedSections((state) => state.value);
  const setFolded = useFoldedSections((state) => state.set);

  // One list: each section starts right under the one before it, and they scroll together.
  return (
    <div
      data-slot="work-sidebar-list"
      className="flex min-h-0 flex-1 flex-col gap-4 overflow-x-hidden overflow-y-auto overscroll-contain px-2 pt-(--ui-bar-inset) pb-2"
    >
      {visibleIds.map((id) => (
        <WorkSidebarSection
          key={id}
          section={sectionMap[id]}
          checklist={id === "workspaces" ? checklist : undefined}
          open={!folded.includes(id)}
          onToggle={() => setFolded((ids) => toggleSection(ids, id))}
        />
      ))}
    </div>
  );
}
