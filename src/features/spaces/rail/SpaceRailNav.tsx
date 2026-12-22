import { useEffect, useMemo, useState, type ReactNode, type DragEvent } from "react";
import { FolderMinus, FolderPlus, Pencil, Plus, Ungroup } from "lucide-react";
import {
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  RenameItemDialog,
  Text,
  SpaceRailItem,
  useTouch,
  type SpaceRailDropPosition,
} from "@misty/ui";
import type { WorkspaceView } from "@/features/app-windows";
import {
  GlobalCreateSpaceDialog,
  SpaceAvatar,
  spaceChatPath,
  useSpacesStore,
  type Space,
} from "@/features/spaces";
import {
  shellOpenRoute,
  shellSwitchSpace,
  useShellActiveSpace,
  useShellAttentionCounts,
  useShellFocusedRoute,
  type SpaceAttentionMark,
} from "@/shell/shell_navigation_port";
import {
  addSpaceToGroup,
  createSpaceGroup,
  groupEntryKey,
  moveRailEntry,
  removeSpaceFromGroup,
  renameSpaceGroup,
  reorderSpaceInGroup,
  spaceEntryKey,
  toggleSpaceGroup,
  ungroupSpaces,
  useSpaceRailGroups,
  type SpaceRailGroupDef,
} from "./space_rail_groups";

import { SpaceEntries, SpaceEntry, GroupEntry } from "./SpacePickerRows";

const dragMime = "application/x-misty-rail-entry";

type RailEntry =
  | { kind: "space"; key: string; space: Space }
  | { kind: "group"; key: string; group: SpaceRailGroupDef; spaces: Space[] };

type DropHint = { targetKey: string; position: SpaceRailDropPosition } | null;

function combineMarks(marks: (SpaceAttentionMark | undefined)[]): SpaceAttentionMark {
  return marks.reduce<SpaceAttentionMark>(
    (all, mark) => ({
      count: all.count + (mark?.count ?? 0),
      state: all.state === "waiting" ? "waiting" : (mark?.state ?? all.state),
    }),
    { count: 0 },
  );
}

function zoneOf(event: DragEvent<HTMLElement>, allowInside: boolean): SpaceRailDropPosition {
  const rect = event.currentTarget.getBoundingClientRect();
  const ratio = rect.height > 0 ? (event.clientY - rect.top) / rect.height : 0.5;
  if (!allowInside) return ratio < 0.5 ? "before" : "after";
  if (ratio < 0.25) return "before";
  if (ratio > 0.75) return "after";
  return "inside";
}

export function SpaceRailNav(props: {
  start?: ReactNode;
  picker?: {
    query: string;
    selectedId?: string | null;
    keepWindowSpace?: boolean;
    modeForSpace?: (spaceId: string) => string;
    onPick(space?: Space): void;
  };
  side: "left" | "right";
  onOpen?: (view: WorkspaceView) => void;
}) {
  const spaces = useSpacesStore((state) => state.spaces);
  const invitations = useSpacesStore((state) => state.invitations.length);
  const openSpace = useShellActiveSpace();
  const focusedRoute = useShellFocusedRoute();
  const counts = useShellAttentionCounts();
  const groups = useSpaceRailGroups((state) => state.value.groups);
  const order = useSpaceRailGroups((state) => state.value.order);
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [dropHint, setDropHint] = useState<DropHint>(null);
  const [renamingGroup, setRenamingGroup] = useState<SpaceRailGroupDef | null>(null);

  useEffect(() => void useSpaceRailGroups.getState().load(), []);

  const touch = useTouch();
  const path = focusedRoute.split("?")[0] ?? "";
  const isNewTab = !touch && (!path || path === "/new");
  const tooltipSide = props.side === "right" ? "left" : "right";

  const selectSpace = (space: Space) => {
    if (!props.picker?.keepWindowSpace && space.id !== openSpace?.id) shellSwitchSpace(space.id);
    props.picker?.onPick(space);
    if (!props.picker && isNewTab) shellOpenRoute(spaceChatPath(space.id));
  };

  const { entries, visibleKeys, groupBySpace } = useMemo(() => {
    const byId = new Map(spaces.map((space) => [space.id, space]));
    const spaceToGroup = new Map<string, SpaceRailGroupDef>();
    for (const group of groups) {
      for (const id of group.spaceIds) {
        if (byId.has(id) && !spaceToGroup.has(id)) spaceToGroup.set(id, group);
      }
    }
    const rawEntries = new Map<string, RailEntry>();
    for (const space of spaces) {
      const group = spaceToGroup.get(space.id);
      if (!group) {
        const key = spaceEntryKey(space.id);
        rawEntries.set(key, { kind: "space", key, space });
        continue;
      }
      const key = groupEntryKey(group.id);
      if (rawEntries.has(key)) continue;
      const members = group.spaceIds
        .map((id) => byId.get(id))
        .filter((item): item is Space => Boolean(item));
      if (members.length) rawEntries.set(key, { kind: "group", key, group, spaces: members });
    }
    const ordered: RailEntry[] = [];
    const seen = new Set<string>();
    for (const key of order) {
      const entry = rawEntries.get(key);
      if (entry && !seen.has(key)) {
        seen.add(key);
        ordered.push(entry);
      }
    }
    for (const [key, entry] of rawEntries) {
      if (!seen.has(key)) ordered.push(entry);
    }
    return {
      entries: ordered,
      visibleKeys: ordered.map((entry) => entry.key),
      groupBySpace: spaceToGroup,
    };
  }, [spaces, groups, order]);

  // Filter only after computing the full order so edits while searching keep hidden entries in place.
  const query = props.picker?.query;
  const [foldedMatches, setFoldedMatches] = useState<string[]>([]);
  useEffect(() => setFoldedMatches([]), [query]);
  const filtered = query
    ? entries.flatMap<RailEntry>((entry) => {
        const matches = (space: Space) => space.name.toLocaleLowerCase().includes(query);
        if (entry.kind === "space") return matches(entry.space) ? [entry] : [];
        const members = entry.group.name.toLocaleLowerCase().includes(query)
          ? entry.spaces
          : entry.spaces.filter(matches);
        return members.length ? [{ ...entry, spaces: members }] : [];
      })
    : entries;
  const availableGroups = entries.flatMap((entry) => (entry.kind === "group" ? [entry.group] : []));
  const activeDragKey = (event: DragEvent) => {
    const transferred = event.dataTransfer.getData(dragMime);
    return !transferred || transferred === draggingKey ? draggingKey : null;
  };

  const endDrag = () => {
    setDraggingKey(null);
    setDropHint(null);
  };

  const renderSpaceItem = (space: Space, group?: SpaceRailGroupDef) => {
    const mark = counts.bySpace.get(space.id);
    const otherGroups = availableGroups.filter((candidate) => candidate.id !== group?.id);
    const sKey = spaceEntryKey(space.id);
    const hint = dropHint?.targetKey === sKey ? dropHint.position : null;

    const activeSpaceId =
      props.picker?.selectedId !== undefined ? props.picker.selectedId : openSpace?.id;

    return (
      <SpaceEntry
        key={space.id}
        picker={Boolean(props.picker)}
        mode={props.picker?.modeForSpace?.(space.id)}
        actions={
          <>
            <MenuSubmenu icon={<FolderPlus />} label="Add to group">
              {otherGroups.map((candidate) => (
                <MenuItem
                  key={candidate.id}
                  label={candidate.name}
                  onSelect={() => addSpaceToGroup(candidate.id, space.id)}
                />
              ))}
              {otherGroups.length ? <MenuSeparator /> : null}
              <MenuItem
                icon={<Plus />}
                label="New group"
                onSelect={() => createSpaceGroup([space.id], "Group", visibleKeys)}
              />
            </MenuSubmenu>
            {group ? (
              <MenuItem
                icon={<FolderMinus />}
                label="Remove from group"
                onSelect={() => removeSpaceFromGroup(space.id, undefined, "after", visibleKeys)}
              />
            ) : null}
          </>
        }
        label={space.name}
        compact={Boolean(group)}
        selected={space.id === activeSpaceId}
        count={mark?.count}
        state={mark?.state}
        tooltipSide={tooltipSide}
        dropPosition={hint}
        draggable
        onSelect={() => selectSpace(space)}
        onDragStart={(event) => {
          event.stopPropagation();
          event.dataTransfer.setData(dragMime, sKey);
          event.dataTransfer.effectAllowed = "move";
          setDraggingKey(sKey);
        }}
        onDragOver={(event) => {
          const source = activeDragKey(event);
          if (!source || source === sKey) return;
          const sourceIsSpace = source.startsWith("space:");
          if (!sourceIsSpace && group) return;
          event.preventDefault();
          event.stopPropagation();
          event.dataTransfer.dropEffect = "move";
          const allowInside = sourceIsSpace && !group;
          setDropHint({ targetKey: sKey, position: zoneOf(event, allowInside) });
        }}
        onDragLeave={() => {
          if (dropHint?.targetKey === sKey) setDropHint(null);
        }}
        onDrop={(event) => {
          const source = activeDragKey(event);
          if (!source || source === sKey) return;
          const sourceIsSpace = source.startsWith("space:");
          if (!sourceIsSpace && group) return;
          event.preventDefault();
          event.stopPropagation();
          const pos = zoneOf(event, sourceIsSpace && !group);
          if (group) {
            const sourceId = source.slice("space:".length);
            reorderSpaceInGroup(
              group.id,
              sourceId,
              space.id,
              pos === "before" ? "before" : "after",
            );
          } else if (pos === "inside" && sourceIsSpace) {
            const sourceId = source.slice("space:".length);
            createSpaceGroup([space.id, sourceId], "Group", visibleKeys);
          } else {
            moveRailEntry(source, sKey, pos === "before" ? "before" : "after", visibleKeys);
          }
          endDrag();
        }}
        onDragEnd={endDrag}
      >
        <SpaceAvatar
          space={space}
          className={props.picker ? "size-6" : "size-full rounded-[inherit]"}
          fallbackClassName="text-body font-semibold"
        />
      </SpaceEntry>
    );
  };

  return (
    <>
      <SpaceEntries
        picker={Boolean(props.picker)}
        start={props.start}
        label="Spaces"
        className="pt-[var(--pane-seam-top,0px)] pb-16"
        onDragOver={(event) => {
          const source = activeDragKey(event);
          if (!source || !source.startsWith("space:")) return;
          const sid = source.slice("space:".length);
          if (!groupBySpace.has(sid)) return;
          event.preventDefault();
          event.dataTransfer.dropEffect = "move";
        }}
        onDrop={(event) => {
          const source = activeDragKey(event);
          if (!source || !source.startsWith("space:")) return;
          const sid = source.slice("space:".length);
          if (!groupBySpace.has(sid)) return;
          event.preventDefault();
          removeSpaceFromGroup(sid, undefined, "after", visibleKeys);
          endDrag();
        }}
      >
        {query && !filtered.length && !props.start ? (
          <Text className="p-2" tone="muted">
            No Spaces match
          </Text>
        ) : null}
        {filtered.map((entry) => {
          if (entry.kind === "space") return renderSpaceItem(entry.space);
          const { group, spaces: members, key: gKey } = entry;
          const expanded = query ? !foldedMatches.includes(group.id) : group.expanded;
          const toggle = () => {
            if (!query) return toggleSpaceGroup(group.id);
            setFoldedMatches((ids) =>
              expanded ? [...ids, group.id] : ids.filter((id) => id !== group.id),
            );
          };
          const groupMark = combineMarks(members.map((space) => counts.bySpace.get(space.id)));
          const groupSelected = members.some((space) => space.id === openSpace?.id);
          const hint = dropHint?.targetKey === gKey ? dropHint.position : null;

          return (
            <GroupEntry
              key={group.id}
              picker={Boolean(props.picker)}
              actions={
                <>
                  <MenuItem label={expanded ? "Collapse" : "Expand"} onSelect={toggle} />
                  <MenuItem
                    icon={<Pencil />}
                    label="Rename group"
                    onSelect={() => setRenamingGroup(group)}
                  />
                  <MenuSeparator />
                  <MenuItem
                    icon={<Ungroup />}
                    label="Ungroup"
                    onSelect={() => ungroupSpaces(group.id)}
                  />
                </>
              }
              label={group.name}
              expanded={expanded}
              selected={groupSelected}
              count={groupMark.count}
              state={groupMark.state}
              tooltipSide={tooltipSide}
              dropPosition={hint}
              draggable
              previews={members.slice(0, 4).map((space) => (
                <SpaceAvatar
                  key={space.id}
                  space={space}
                  className="size-full rounded-[inherit]"
                  fallbackClassName="text-micro font-semibold"
                />
              ))}
              onToggle={toggle}
              onDragStart={(event) => {
                event.stopPropagation();
                event.dataTransfer.setData(dragMime, gKey);
                event.dataTransfer.effectAllowed = "move";
                setDraggingKey(gKey);
              }}
              onDragOver={(event) => {
                const source = activeDragKey(event);
                if (!source || source === gKey) return;
                const sourceIsSpace = source.startsWith("space:");
                const sourceId = sourceIsSpace ? source.slice("space:".length) : "";
                const alreadyInside = sourceIsSpace && group.spaceIds.includes(sourceId);
                event.preventDefault();
                event.stopPropagation();
                event.dataTransfer.dropEffect = "move";
                const pos = zoneOf(event, sourceIsSpace && !alreadyInside);
                setDropHint({ targetKey: gKey, position: pos });
              }}
              onDragLeave={() => {
                if (dropHint?.targetKey === gKey) setDropHint(null);
              }}
              onDrop={(event) => {
                const source = activeDragKey(event);
                if (!source || source === gKey) return;
                const sourceIsSpace = source.startsWith("space:");
                const sourceId = sourceIsSpace ? source.slice("space:".length) : "";
                const alreadyInside = sourceIsSpace && group.spaceIds.includes(sourceId);
                event.preventDefault();
                event.stopPropagation();
                const pos = zoneOf(event, sourceIsSpace && !alreadyInside);
                if (pos === "inside" && sourceIsSpace && !alreadyInside) {
                  addSpaceToGroup(group.id, sourceId);
                } else {
                  moveRailEntry(source, gKey, pos === "before" ? "before" : "after", visibleKeys);
                }
                endDrag();
              }}
              onDragEnd={endDrag}
            >
              {members.map((space) => renderSpaceItem(space, group))}
            </GroupEntry>
          );
        })}
        {!props.picker ? (
          <GlobalCreateSpaceDialog>
            {(createSpace) => (
              <SpaceRailItem
                label="New Space"
                count={invitations}
                tooltipSide={tooltipSide}
                onSelect={createSpace}
              >
                <Plus />
              </SpaceRailItem>
            )}
          </GlobalCreateSpaceDialog>
        ) : null}
      </SpaceEntries>
      {renamingGroup ? (
        <RenameItemDialog
          key={renamingGroup.id}
          title="Rename group"
          initialName={renamingGroup.name}
          onConfirm={async (name) => renameSpaceGroup(renamingGroup.id, name)}
          onClose={() => setRenamingGroup(null)}
        />
      ) : null}
    </>
  );
}
