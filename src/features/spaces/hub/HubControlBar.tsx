import {
  Bell,
  Bot,
  Brain,
  ChevronDown,
  Clock,
  FolderKanban,
  Inbox,
  Laptop,
  Pencil,
  Plug,
  Plus,
  RotateCcw,
  Sparkles,
  Terminal as TerminalIcon,
  Trash2,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  Popover,
  PopoverContent,
  PopoverTrigger,
  RenameItemDialog,
  StateMark,
  Text,
  cn,
} from "@misty/ui";
import { useRemoteDevicesStore } from "@/features/account";
import { useTerminalLive, type KeptTerminal } from "@/features/agents";
import { MobileBackSlot } from "@/shared/platform/MobileSurface";
import { platform } from "@/shared/platform/os";
import type { HubThreadRow } from "./hub_live";
import {
  ADDABLE_PANES,
  PANE_SHORTCUT_KEYS,
  TILE_TITLES,
  type HubWorkspace,
  type TileId,
} from "./hub_workspaces";

export const PANE_ICONS: Record<TileId, LucideIcon> = {
  terminal: TerminalIcon,
  orchestrator: Sparkles,
  projects: FolderKanban,
  needs_you: Inbox,
  agents: Bot,
  recent: Clock,
  devices: Laptop,
  connectors: Plug,
  skills: Wrench,
  memory: Brain,
};

function formatClock(now: Date, iso: boolean): string {
  if (iso) {
    const y = now.getFullYear();
    const m = String(now.getMonth() + 1).padStart(2, "0");
    const d = String(now.getDate()).padStart(2, "0");
    return `${y}-${m}-${d}`;
  }
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  const day = now.toLocaleDateString(undefined, { weekday: "short" });
  return `${hh}:${mm} · ${day} ${now.getDate()}`;
}

function shortFolder(folder: string): string {
  return folder.split(/[\\/]/).filter(Boolean).pop() || folder || "Shell";
}

export function HubControlBar({
  workspaces,
  activeWorkspace,
  focusedLabel,
  orchestratorName,
  hasBackdrop,
  terminals,
  needsYouThreads,
  recentThreads,
  onSelectWorkspace,
  onCreateWorkspace,
  onRenameWorkspace,
  onDeleteWorkspace,
  onResetWorkspace,
  onAddPane,
  onAttachTerminal,
  onOpenThread,
}: {
  workspaces: HubWorkspace[];
  activeWorkspace: HubWorkspace;
  focusedLabel: string;
  orchestratorName: string;
  hasBackdrop: boolean;
  terminals: KeptTerminal[];
  needsYouThreads: HubThreadRow[];
  recentThreads: HubThreadRow[];
  onSelectWorkspace: (id: string) => void;
  onCreateWorkspace: () => void;
  onRenameWorkspace: (id: string, name: string) => void;
  onDeleteWorkspace: (id: string) => void;
  onResetWorkspace: () => void;
  onAddPane: (kind: TileId) => void;
  onAttachTerminal: (term: KeptTerminal) => void;
  onOpenThread: (thread: HubThreadRow) => void;
}) {
  const [now, setNow] = useState(() => new Date());
  const [isoClock, setIsoClock] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const devices = useRemoteDevicesStore((state) => state.devices);
  const liveById = useTerminalLive((state) => state.byId);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const primaryDevice = devices.find((d) => d.online) ?? devices[0];
  const deviceLabel =
    primaryDevice?.name ||
    (navigator.userAgent.toLowerCase().includes("win") ? "PC" : "Mac");
  const isMac = platform() === "macos";
  const paneTitle = (kind: TileId) =>
    kind === "orchestrator" ? orchestratorName || "Orchestrator" : TILE_TITLES[kind];
  const paneShortcut = (kind: TileId) =>
    isMac ? `⌥${PANE_SHORTCUT_KEYS[kind]}` : `Alt+${PANE_SHORTCUT_KEYS[kind]}`;

  return (
    <header
      className={cn(
        "flex h-(--ui-header) shrink-0 select-none items-center justify-between gap-2 border-b border-charcoal-border px-3 text-control",
        hasBackdrop ? "bg-charcoal-bg/90" : "bg-charcoal-bg",
      )}
      aria-label="Hub control bar"
    >
      {/* modules-left: workspace dropdown + focused pane */}
      <div className="flex min-w-0 items-center gap-1.5">
        <MobileBackSlot />
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <button
              type="button"
              className="inline-flex h-7 items-center gap-1 rounded px-1.5 text-control font-medium text-ink-bright transition-colors hover:bg-row-hover"
            >
              <span className="max-w-32 truncate">{activeWorkspace.name}</span>
              <ChevronDown className="h-3.5 w-3.5 text-ink-muted" aria-hidden="true" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start">
            {workspaces.map((ws) => (
              <MenuCheckItem
                key={ws.id}
                checked={ws.id === activeWorkspace.id}
                closeOnSelect
                label={ws.name}
                onSelect={() => onSelectWorkspace(ws.id)}
              />
            ))}
            <MenuSeparator />
            <MenuItem icon={Plus} label="New workspace" onSelect={onCreateWorkspace} />
            <MenuItem icon={Pencil} label="Rename workspace" onSelect={() => setRenaming(true)} />
            <MenuItem icon={RotateCcw} label="Reset layout" onSelect={onResetWorkspace} />
            {workspaces.length > 1 ? (
              <>
                <MenuSeparator />
                <MenuItem
                  icon={Trash2}
                  label="Delete workspace"
                  danger
                  onSelect={() => onDeleteWorkspace(activeWorkspace.id)}
                />
              </>
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
        {renaming ? (
          <RenameItemDialog
            title="Rename workspace"
            initialName={activeWorkspace.name}
            onConfirm={async (nextName) => {
              onRenameWorkspace(activeWorkspace.id, nextName);
            }}
            onClose={() => setRenaming(false)}
          />
        ) : null}

        <span className="h-3.5 w-px bg-charcoal-border" aria-hidden="true" />

        <Text
          as="span"
          bare
          size="control"
          tone="muted"
          className="max-w-44 truncate"
        >
          {focusedLabel}
        </Text>
      </div>

      {/* modules-center: clock + notifications */}
      <div className="flex items-center gap-1.5">
        <button
          type="button"
          onClick={() => setIsoClock((v) => !v)}
          className="rounded px-1.5 py-0.5 text-control font-medium tabular-nums text-ink-bright transition-colors hover:bg-row-hover"
          title="Click to toggle date format"
        >
          {formatClock(now, isoClock)}
        </button>

        <Popover>
          <PopoverTrigger asChild>
            <button
              type="button"
              aria-label={
                needsYouThreads.length
                  ? `${needsYouThreads.length} notifications`
                  : "Notifications"
              }
              className="relative inline-flex h-7 w-7 items-center justify-center rounded text-ink-muted transition-colors hover:bg-row-hover hover:text-ink-bright"
            >
              <Bell className="h-4 w-4" aria-hidden="true" />
              {needsYouThreads.length > 0 ? (
                <span className="absolute top-1 right-1 h-1.5 w-1.5 rounded-full bg-amber-400" />
              ) : null}
            </button>
          </PopoverTrigger>
          <PopoverContent align="center">
            <div className="flex min-w-64 flex-col gap-2 p-2.5 text-control">
              <div className="flex items-center justify-between border-b border-charcoal-border pb-1.5">
                <Text as="span" bare size="control" tone="bright" className="font-medium">
                  Notifications
                </Text>
                <Text as="span" bare size="meta" tone="muted">
                  {needsYouThreads.length > 0 ? `${needsYouThreads.length} waiting` : "All clear"}
                </Text>
              </div>
              {needsYouThreads.length === 0 && recentThreads.length === 0 ? (
                <Text as="p" bare size="meta" tone="muted" className="py-2 text-center">
                  No notifications right now
                </Text>
              ) : (
                <div className="flex flex-col gap-1">
                  {needsYouThreads.slice(0, 4).map((thread) => (
                    <button
                      key={thread.id}
                      type="button"
                      onClick={() => onOpenThread(thread)}
                      className="flex items-center justify-between gap-2 rounded border border-charcoal-border bg-charcoal-bg px-2.5 py-1.5 text-left hover:bg-row-hover"
                    >
                      <span className="min-w-0 truncate text-ink-bright">
                        {thread.title || "Untitled thread"}
                      </span>
                      <StateMark kind="waiting" label="Waiting for you" />
                    </button>
                  ))}
                  {recentThreads.slice(0, 3).map((thread) => (
                    <button
                      key={thread.id}
                      type="button"
                      onClick={() => onOpenThread(thread)}
                      className="flex items-center justify-between gap-2 rounded px-2.5 py-1.5 text-left hover:bg-row-hover"
                    >
                      <span className="min-w-0 truncate text-ink-muted">
                        {thread.title || "Untitled thread"}
                      </span>
                      <StateMark kind="done" label="Finished" />
                    </button>
                  ))}
                </div>
              )}
            </div>
          </PopoverContent>
        </Popover>
      </div>

      {/* modules-right: herdr status dropdown + add pane (+) */}
      <div className="flex shrink-0 items-center gap-1">
        <Popover>
          <PopoverTrigger asChild>
            <button
              type="button"
              className="inline-flex h-7 items-center gap-1.5 rounded px-1.5 text-control text-ink-bright transition-colors hover:bg-row-hover"
            >
              <StateMark kind="online" label="Online" />
              <span className="max-w-28 truncate">{deviceLabel}</span>
              <span className="tabular-nums text-ink-muted">{terminals.length} sh</span>
            </button>
          </PopoverTrigger>
          <PopoverContent align="end">
            <div className="flex min-w-64 flex-col gap-2 p-2.5 text-control">
              <div className="flex items-center justify-between border-b border-charcoal-border pb-1.5">
                <span className="inline-flex items-center gap-1.5 font-medium text-ink-bright">
                  <Laptop className="h-3.5 w-3.5 text-ink-muted" aria-hidden="true" />
                  <span>{deviceLabel}</span>
                </span>
                <Text as="span" bare size="meta" tone="muted" className="tabular-nums">
                  {terminals.length} shell{terminals.length === 1 ? "" : "s"}
                </Text>
              </div>
              {terminals.length === 0 ? (
                <Text as="p" bare size="meta" tone="muted" className="py-1.5">
                  No open Herdr terminals yet.
                </Text>
              ) : (
                <div className="flex flex-col gap-1">
                  {terminals.map((term) => {
                    const live = liveById[term.id];
                    const state =
                      live?.state === "blocked"
                        ? "waiting"
                        : live?.state === "working" || term.running
                          ? "working"
                          : "done";
                    return (
                      <button
                        key={term.id}
                        type="button"
                        onClick={() => onAttachTerminal(term)}
                        className="flex items-center justify-between gap-2 rounded border border-transparent px-2 py-1.5 text-left hover:border-charcoal-border hover:bg-row-hover"
                      >
                        <span className="flex min-w-0 items-center gap-2">
                          <TerminalIcon
                            className="h-3.5 w-3.5 shrink-0 text-ink-muted"
                            aria-hidden="true"
                          />
                          <span className="min-w-0">
                            <span className="block truncate font-mono text-ink-bright">
                              {term.title || shortFolder(term.folder)}
                            </span>
                            <span className="block truncate text-ink-muted">
                              {live?.agent ? `${live.agent} · ` : ""}
                              {shortFolder(term.folder)}
                            </span>
                          </span>
                        </span>
                        <StateMark
                          kind={state}
                          label={live?.state ?? (term.running ? "running" : "idle")}
                        />
                      </button>
                    );
                  })}
                </div>
              )}
              <div className="flex items-center justify-end border-t border-charcoal-border pt-1.5">
                <button
                  type="button"
                  onClick={() => onAddPane("terminal")}
                  className="inline-flex items-center gap-1 rounded px-2 py-1 font-medium text-ink-bright hover:bg-row-hover"
                >
                  <Plus className="h-3 w-3" aria-hidden="true" />
                  <span>Add terminal pane</span>
                </button>
              </div>
            </div>
          </PopoverContent>
        </Popover>

        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <IconButton label="Add pane" size="sm">
              <Plus />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            {ADDABLE_PANES.map((kind) => (
              <MenuItem
                key={kind}
                icon={PANE_ICONS[kind]}
                label={paneTitle(kind)}
                shortcut={paneShortcut(kind)}
                onSelect={() => onAddPane(kind)}
              />
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </header>
  );
}
