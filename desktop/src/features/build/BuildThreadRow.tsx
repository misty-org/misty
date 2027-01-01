import { memo, useContext, useState } from "react";
import {
  Archive,
  ArchiveRestore,
  Columns2,
  ExternalLink,
  MessageSquare,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Pencil,
  Pin,
  PinOff,
  StickyNote,
  Tag,
  SquarePlus,
  Trash2,
  WifiOff,
} from "lucide-react";
import {
  Badge,
  Checkbox,
  HoverCard,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavRowEnd,
  NavRowFold,
  NavRowLabel,
  Pressable,
  RowActions,
  RowItem,
  RowTools,
  StateMark,
  Text,
  Tooltip,
  usePointerDrag,
} from "@misty-ui/desktop";
import { openRouteInNewWindow } from "@app/windows";
import { requestOpenRoute } from "@shared/lib/openRoute";
import type { OpenPlace } from "@app/shell/spaceNavigation";
import type { UnifiedSessionStatus } from "@features/agents/sessions";
import { SyncStatusDot } from "@features/account/sync";
import { buildThreadPath, THREAD_LABEL_PRESETS, type BuildThread } from "./buildThreads";
import { toggleBuildThreadLabel, toggleBuildThreadPin } from "./buildThreadActions";
import { ChatItems } from "./list/ChatItems";
import { ChatSelectionContext } from "./list/Selection";
import { BuildThreadCard } from "./BuildThreadCard";
import { threadAgentNames, threadIcon } from "./workspaces/WorkspaceEngineIcon";

export function StatusDot({ status }: { status: UnifiedSessionStatus }) {
  if (status === "idle") return null;
  return <StateMark kind={status === "working" ? "working" : "waiting"} className="relative" />;
}

/** Rows stop going further in here, and so do the branches that lead to them. */
export const deepestLevel = 4;

/**
 * Where a nested row starts. Each level shifts the row's margin one icon+gap further in,
 * so the row's hover/active fill starts cleanly past the branch line instead of covering it.
 */
export function rowIndent(level: number) {
  if (level <= 0) return undefined;
  return {
    marginInlineStart: `calc(${Math.min(level, deepestLevel)} * (var(--ui-icon) + var(--ui-row-gap)))`,
  };
}

/** The last actions of a thread's row in the sidebar. */
export function BuildThreadItems({
  archived = false,
  onRename,
  onArchive,
  onDelete,
}: {
  archived?: boolean;
  onRename(): void;
  /** Archives it, or brings an archived one back. */
  onArchive(): void;
  onDelete(): void;
}) {
  return (
    <>
      <MenuItem icon={Pencil} label="Rename" onSelect={onRename} />
      <MenuItem
        icon={archived ? ArchiveRestore : Archive}
        label={archived ? "Restore" : "Archive"}
        onSelect={onArchive}
      />
      <MenuItem icon={Trash2} label="Delete" danger onSelect={onDelete} />
    </>
  );
}

export const BuildThreadRow = memo(function BuildThreadRow({
  scope,
  thread,
  status,
  active,
  subtitle,
  stateLine = false,
  hostOffline = false,
  hostOfflineName,
  level = 1,
  hasChildren = false,
  childrenOpen = true,
  collapsedStatus = "idle",
  onToggleChildren,
  onSelect,
  onSplit,
  onRename,
  onArchive,
  onDelete,
}: {
  scope?: string;
  thread: BuildThread;
  status: UnifiedSessionStatus;
  active: boolean;
  subtitle?: string;
  /** The subtitle says where the chat stands, so it goes before the branch. */
  stateLine?: boolean;
  hostOffline?: boolean;
  hostOfflineName?: string;
  /** 0 at the list's own edge, 1 under its folder or parent thread. */
  level?: number;
  hasChildren?: boolean;
  childrenOpen?: boolean;
  collapsedStatus?: UnifiedSessionStatus;
  onToggleChildren?: () => void;
  // These are given the thread, so a list can hand every row the same function and only the rows that changed are drawn.
  onSelect(thread: BuildThread): void;
  onSplit(thread: BuildThread, place: OpenPlace): void;
  onRename(thread: BuildThread): void;
  onArchive(thread: BuildThread): void;
  onDelete(thread: BuildThread): void;
}) {
  const [menuOpen, setMenuOpen] = useState(false);
  const selection = useContext(ChatSelectionContext);
  const picked = selection?.selected.has(thread.id) ?? false;
  const drag = usePointerDrag({
    id: thread.id,
    label: thread.title,
    scope: "sidebar-chat",
    carries: { "workspace-place": buildThreadPath(thread.id) },
  });
  const shownStatus = hasChildren && !childrenOpen ? collapsedStatus : status;

  const actions = () => (
    <>
      {scope ? (
        <>
          <MenuItem
            icon={thread.pinned ? PinOff : Pin}
            label={thread.pinned ? "Unpin thread" : "Pin thread"}
            onSelect={() => toggleBuildThreadPin(scope, thread.id)}
          />
          <MenuSubmenu icon={Tag} label="Labels">
            {THREAD_LABEL_PRESETS.map((preset) => (
              <MenuCheckItem
                key={preset.id}
                label={preset.name}
                checked={(thread.labels ?? []).some((l) => l.id === preset.id)}
                onCheckedChange={() => toggleBuildThreadLabel(scope, thread.id, preset)}
              />
            ))}
          </MenuSubmenu>
          <MenuSeparator />
          <ChatItems scope={scope} thread={thread} onOpen={() => onSelect(thread)} />
        </>
      ) : null}
      <MenuItem
        icon={SquarePlus}
        label="Open in new tab"
        onSelect={() => requestOpenRoute(buildThreadPath(thread.id), true)}
      />
      <MenuSubmenu icon={Columns2} label="Split">
        <MenuItem icon={PanelRight} label="Split right" onSelect={() => onSplit(thread, "right")} />
        <MenuItem icon={PanelLeft} label="Split left" onSelect={() => onSplit(thread, "left")} />
        <MenuItem icon={PanelBottom} label="Split down" onSelect={() => onSplit(thread, "down")} />
        <MenuItem icon={PanelTop} label="Split up" onSelect={() => onSplit(thread, "up")} />
      </MenuSubmenu>
      <MenuItem
        icon={ExternalLink}
        label="Open in new window"
        onSelect={() => void openRouteInNewWindow(buildThreadPath(thread.id))}
      />
      <MenuSeparator />
      <BuildThreadItems
        archived={thread.archived}
        onRename={() => onRename(thread)}
        onArchive={() => onArchive(thread)}
        onDelete={() => onDelete(thread)}
      />
    </>
  );

  const rowAriaLabel = [
    thread.title,
    threadAgentNames(thread),
    hostOffline ? `${hostOfflineName || "Computer"} offline, read-only` : subtitle,
  ]
    .filter(Boolean)
    .join(", ");

  const card = () => (
    <BuildThreadCard
      scope={scope}
      thread={thread}
      status={shownStatus}
      offline={hostOffline}
      offlineName={hostOfflineName}
    />
  );

  return (
    <HoverCard card={card}>
      <RowItem
        hover="row"
        tone="chrome"
        selected={active}
        data-build-thread={thread.id}
        data-host-offline={hostOffline ? "true" : undefined}
        className="group/nav-row"
        style={rowIndent(level)}
      >
        {selection ? (
          <Checkbox
            className="relative"
            aria-label={`Select ${thread.title}`}
            checked={picked}
            onCheckedChange={() => selection.toggle(thread.id)}
          />
        ) : null}
        <Pressable
          type="button"
          aria-current={active ? "page" : undefined}
          className="flex min-w-0 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
          data-reorder-handle={selection ? undefined : ""}
          data-reorder-preview=""
          onPointerDown={selection ? undefined : drag}
          onClick={() => (selection ? selection.toggle(thread.id) : onSelect(thread))}
          aria-label={rowAriaLabel}
        >
          <span className="flex shrink-0 items-center justify-center">
            {thread.engine ? threadIcon(thread) : <MessageSquare />}
          </span>
          <NavRowLabel bright={active} className="min-w-0 text-meta">
            {thread.title}
          </NavRowLabel>
        </Pressable>
        {hasChildren && onToggleChildren ? (
          <NavRowFold name={thread.title} open={childrenOpen} onToggle={onToggleChildren} />
        ) : null}
        <NavRowEnd>
          {(thread.labels ?? []).slice(0, 1).map((label) => (
            <Badge key={label.id} variant="outline">
              {label.name}
            </Badge>
          ))}
          {hostOffline ? (
            <Tooltip
              content={`${hostOfflineName || "This computer"} is offline — click to read last synced copy`}
            >
              <Text
                as="span"
                bare
                size="micro"
                tone="waiting"
                className="flex shrink-0 items-center gap-1"
                data-testid="thread-offline-indicator"
              >
                <WifiOff aria-hidden="true" />
                Offline
              </Text>
            </Tooltip>
          ) : thread.worktreeBranch && !(stateLine && subtitle) ? (
            <Text size="micro" tone="muted" className="max-w-24 shrink-0">
              {thread.worktreeBranch}
            </Text>
          ) : subtitle ? (
            <Text size="micro" tone="muted" className="max-w-24 shrink-0">
              {subtitle}
            </Text>
          ) : null}
          <StatusDot status={shownStatus} />
        </NavRowEnd>
        <div className="relative flex min-w-6 shrink-0 items-center justify-end gap-0.5">
          {thread.note?.trim() ? (
            <Tooltip content={thread.note.trim()}>
              <Text bare tone="muted" className="relative flex shrink-0 items-center">
                <StickyNote aria-label="Has a note" />
              </Text>
            </Tooltip>
          ) : null}
          <SyncStatusDot itemId={thread.id} />
          <RowTools reveal={menuOpen ? "always" : "hover"}>
            <RowActions
              label={`${thread.title} actions`}
              width="sm"
              onOpenChange={setMenuOpen}
              className={menuOpen ? "opacity-100" : undefined}
            >
              {actions}
            </RowActions>
          </RowTools>
        </div>
      </RowItem>
    </HoverCard>
  );
});
