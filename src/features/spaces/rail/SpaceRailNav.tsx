import { useEffect, useMemo, useState, type ReactNode, type DragEvent } from "react";
import { FolderMinus, FolderPlus, Pencil, Plus, Ungroup } from "lucide-react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  RenameItemDialog,
  SpaceRail,
  SpaceRailGroup,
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
  side: "left" | "right";
  onOpen?: (view: WorkspaceView) => void;
}) {
  const allSpaces = useSpacesStore((state) => state.spaces);
  const hasHome = Boolean(props.start);
  const spaces = useMemo(
    () => (hasHome ? allSpaces.filter((space) => !space.is_personal) : allSpaces),
    [allSpaces, hasHome],
  );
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
    if (space.id !== openSpace?.id) shellSwitchSpace(space.id);
    else if (isNewTab) shellOpenRoute(spaceChatPath(space.id));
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

  const activeDragKey = (event: DragEvent) => event.dataTransfer.getData(dragMime) || draggingKey;

  const endDrag = () => {
    setDraggingKey(null);
    setDropHint(null);
  };

  const renderSpaceItem = (space: Space, group?: SpaceRailGroupDef) => {
    const mark = counts.bySpace.get(space.id);
    const otherGroups = groups.filter((candidate) => candidate.id !== group?.id);
    const sKey = spaceEntryKey(space.id);
    const hint = dropHint?.targetKey === sKey ? dropHint.position : null;

    return (
      <ContextMenu key={space.id}>
        <ContextMenuTrigger asChild>
          <div className="flex shrink-0">
            <SpaceRailItem
              label={space.name}
              compact={Boolean(group)}
              selected={space.id === openSpace?.id}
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
                className="size-full rounded-[inherit]"
                fallbackClassName="text-body font-semibold"
              />
            </SpaceRailItem>
          </div>
        </ContextMenuTrigger>
        <ContextMenuContent>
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
        </ContextMenuContent>
      </ContextMenu>
    );
  };

  return (
    <>
      <SpaceRail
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
        {entries.map((entry) => {
          if (entry.kind === "space") return renderSpaceItem(entry.space);
          const { group, spaces: members, key: gKey } = entry;
          const groupMark = combineMarks(members.map((space) => counts.bySpace.get(space.id)));
          const groupSelected = members.some((space) => space.id === openSpace?.id);
          const hint = dropHint?.targetKey === gKey ? dropHint.position : null;

          return (
            <ContextMenu key={group.id}>
              <ContextMenuTrigger asChild>
                <div className="flex shrink-0">
                  <SpaceRailGroup
                    label={group.name}
                    expanded={group.expanded}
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
                    onToggle={() => toggleSpaceGroup(group.id)}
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
                        moveRailEntry(
                          source,
                          gKey,
                          pos === "before" ? "before" : "after",
                          visibleKeys,
                        );
                      }
                      endDrag();
                    }}
                    onDragEnd={endDrag}
                  >
                    {members.map((space) => renderSpaceItem(space, group))}
                  </SpaceRailGroup>
                </div>
              </ContextMenuTrigger>
              <ContextMenuContent>
                <MenuItem
                  label={group.expanded ? "Collapse" : "Expand"}
                  onSelect={() => toggleSpaceGroup(group.id)}
                />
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
              </ContextMenuContent>
            </ContextMenu>
          );
        })}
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
      </SpaceRail>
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
