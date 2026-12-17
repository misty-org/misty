import type { ComponentProps, ReactNode } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  CountMark,
  FoldChevron,
  NavBranch,
  NavList,
  NavRow,
  OverflowFadeText,
  RowActions,
  RowTools,
  Separator,
  SpaceRail,
  SpaceRailGroup,
  SpaceRailItem,
  StateMark,
  Text,
} from "@misty/ui";

type EntryProps = { picker?: boolean; actions: ReactNode };
type Item = ComponentProps<typeof SpaceRailItem>;
type Group = ComponentProps<typeof SpaceRailGroup>;

export function SpaceEntries({
  picker,
  ...props
}: ComponentProps<typeof SpaceRail> & { picker?: boolean }) {
  if (!picker) return <SpaceRail {...props} />;
  return (
    <NavList onDragOver={props.onDragOver} onDrop={props.onDrop}>
      {props.start}
      {props.children}
    </NavList>
  );
}

function RailMenu({ actions, children }: { actions: ReactNode; children: ReactNode }) {
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div className="flex shrink-0">{children}</div>
      </ContextMenuTrigger>
      <ContextMenuContent>{actions}</ContextMenuContent>
    </ContextMenu>
  );
}

function PickerRow({
  entry,
  mode,
  actions,
}: {
  entry: Item | Group;
  mode?: string;
  actions: ReactNode;
}) {
  const group = "expanded" in entry;
  const { label, selected, dropPosition, count = 0, state } = entry;
  return (
    <div className="min-w-0">
      {dropPosition === "before" ? <Separator strong /> : null}
      <div className="group/row relative flex min-w-0 items-center">
        <NavRow
          tone="page"
          face={!group}
          nested={!group && entry.compact}
          className="min-w-0 flex-1"
          current={selected && !(group && entry.expanded)}
          selected={dropPosition === "inside"}
          data-space-picker-row={group ? "group" : "space"}
          aria-label={label}
          aria-expanded={group ? entry.expanded : undefined}
          onClick={group ? entry.onToggle : entry.onSelect}
          draggable={entry.draggable}
          onDragStart={entry.onDragStart}
          onDragOver={entry.onDragOver}
          onDragLeave={entry.onDragLeave}
          onDrop={entry.onDrop}
          onDragEnd={entry.onDragEnd}
        >
          {group ? <FoldChevron open={entry.expanded} /> : entry.children}
          <OverflowFadeText className="min-w-0 flex-1">{label}</OverflowFadeText>
          {mode ? (
            <Text tone="muted" size="meta">
              {mode}
            </Text>
          ) : null}
          {group && entry.expanded ? null : (
            <>
              <CountMark count={count} label={`${count} unread`} />
              {state ? <StateMark kind={state} /> : null}
            </>
          )}
        </NavRow>
        <RowTools reveal="cover">
          <RowActions label={`${label} actions`}>{actions}</RowActions>
        </RowTools>
      </div>
      {group && entry.expanded ? <NavBranch>{entry.children}</NavBranch> : null}
      {dropPosition === "after" ? <Separator strong /> : null}
    </div>
  );
}

export function SpaceEntry({
  picker,
  mode,
  actions,
  ...entry
}: Item & EntryProps & { mode?: string }) {
  if (picker) return <PickerRow entry={entry} mode={mode} actions={actions} />;
  return (
    <RailMenu actions={actions}>
      <SpaceRailItem {...entry} />
    </RailMenu>
  );
}

export function GroupEntry({ picker, actions, ...entry }: Group & EntryProps) {
  if (picker) return <PickerRow entry={entry} actions={actions} />;
  return (
    <RailMenu actions={actions}>
      <SpaceRailGroup {...entry} />
    </RailMenu>
  );
}
