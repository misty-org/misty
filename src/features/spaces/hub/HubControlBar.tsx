import {
  Bell,
  Bot,
  Brain,
  Network,
  Clock,
  FolderKanban,
  Inbox,
  Laptop,
  Pencil,
  Plug,
  Plus,
  RotateCcw,
  Terminal as TerminalIcon,
  Trash2,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  ConfirmDeleteDialog,
  FramedBar,
  ListRow,
  MenuTrigger,
  PopoverBody,
  PopoverHeader,
  PopoverText,
  Surface,
  OverflowFadeText,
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
  Text,
} from "@misty/ui";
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
  orchestrator: Network,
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
  return `${hh}:${mm}, ${day} ${now.getDate()}`;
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
  const [rename, setRename] = useState<HubWorkspace | null>(null);
  const [deleting, setDeleting] = useState<HubWorkspace | null>(null);
  const [notifications, setNotifications] = useState(false);
  const [terminalPicker, setTerminalPicker] = useState(false);
  const liveById = useTerminalLive((state) => state.byId);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  // This picker comes from terminalAPI.list(): local project shells only.
  // The Devices tile handles other computers and Herdr keeps its own scope.
  const deviceLabel = "This computer";
  const isMac = platform() === "macos";
  const paneTitle = (kind: TileId) =>
    kind === "orchestrator" ? orchestratorName || "Orchestrator" : TILE_TITLES[kind];
  const paneShortcut = (kind: TileId) =>
    isMac ? `⌥${PANE_SHORTCUT_KEYS[kind]}` : `Alt+${PANE_SHORTCUT_KEYS[kind]}`;

  const shells = `${terminals.length} shell${terminals.length === 1 ? "" : "s"}`;
  return (
    <Surface
      as="header"
      className="@container min-w-0 shrink-0"
      tone={hasBackdrop ? "workspace" : "page"}
    >
      <FramedBar
        aria-label="Hub control bar"
        start={
          <>
            <MobileBackSlot />
            <DropdownMenu>
              <MenuTrigger
                label={`Workspace: ${activeWorkspace.name}`}
                value={activeWorkspace.name}
                className="max-w-44 shrink"
              />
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
                <MenuItem
                  icon={Pencil}
                  label="Rename workspace"
                  onSelect={() => setRename(activeWorkspace)}
                />
                <MenuItem icon={RotateCcw} label="Reset layout" onSelect={onResetWorkspace} />
                {workspaces.length > 1 ? (
                  <>
                    <MenuSeparator />
                    <MenuItem
                      icon={Trash2}
                      label="Delete workspace"
                      danger
                      onSelect={() => setDeleting(activeWorkspace)}
                    />
                  </>
                ) : null}
              </DropdownMenuContent>
            </DropdownMenu>
            <Text size="control" tone="muted" className="hidden min-w-0 max-w-44 @xl:block" full>
              {focusedLabel}
            </Text>
          </>
        }
      >
        <Button
          variant="quiet"
          className="hidden tabular-nums @lg:inline-flex"
          aria-label={`Change date format, ${formatClock(now, isoClock)}`}
          onClick={() => setIsoClock((v) => !v)}
        >
          {formatClock(now, isoClock)}
        </Button>

        <Popover open={notifications} onOpenChange={setNotifications}>
          <PopoverTrigger asChild>
            <IconButton
              label={
                needsYouThreads.length ? `${needsYouThreads.length} notifications` : "Notifications"
              }
              state={needsYouThreads.length ? "waiting" : undefined}
            >
              <Bell />
            </IconButton>
          </PopoverTrigger>
          <PopoverContent align="end" aria-label="Notifications">
            <PopoverHeader
              title="Notifications"
              detail={needsYouThreads.length ? `${needsYouThreads.length} waiting` : "All clear"}
            />
            <PopoverBody>
              <Button
                variant="quiet"
                className="tabular-nums @lg:hidden"
                onClick={() => setIsoClock((v) => !v)}
              >
                {formatClock(now, isoClock)}
              </Button>
              {needsYouThreads.length === 0 && recentThreads.length === 0 ? (
                <PopoverText>No notifications right now</PopoverText>
              ) : (
                <div className="flex min-w-0 flex-col gap-0.5 overflow-y-auto">
                  {[...needsYouThreads.slice(0, 4), ...recentThreads.slice(0, 3)].map((thread) => (
                    <ListRow
                      key={thread.id}
                      label={thread.title || "Untitled thread"}
                      state={
                        needsYouThreads.includes(thread)
                          ? { kind: "waiting", label: "Waiting for you" }
                          : { kind: "done", label: "Finished" }
                      }
                      onOpen={() => {
                        setNotifications(false);
                        onOpenThread(thread);
                      }}
                    />
                  ))}
                </div>
              )}
            </PopoverBody>
          </PopoverContent>
        </Popover>
        <Popover open={terminalPicker} onOpenChange={setTerminalPicker}>
          <PopoverTrigger asChild>
            <Button
              variant="quiet"
              aria-label={`Terminals on ${deviceLabel}, ${shells}`}
              className="gap-1.5"
            >
              <Laptop aria-hidden />
              <OverflowFadeText className="hidden max-w-28 @2xl:block">
                {deviceLabel}
              </OverflowFadeText>
              <Text size="meta" tone="muted" className="hidden tabular-nums @md:block">
                {shells}
              </Text>
            </Button>
          </PopoverTrigger>
          <PopoverContent align="end" aria-label="Terminals">
            <PopoverHeader title={deviceLabel} detail={shells} />
            <PopoverBody>
              {terminals.length === 0 ? (
                <PopoverText>No open project shells on this computer.</PopoverText>
              ) : (
                <div className="flex max-h-72 min-w-0 flex-col gap-0.5 overflow-y-auto">
                  {terminals.map((term) => {
                    const live = liveById[term.id];
                    const kind =
                      live?.state === "blocked"
                        ? "waiting"
                        : live?.state === "working" || term.running
                          ? "working"
                          : "done";
                    return (
                      <ListRow
                        key={term.id}
                        leading={TerminalIcon}
                        label={term.title || shortFolder(term.folder)}
                        description={[live?.agent, shortFolder(term.folder)]
                          .filter(Boolean)
                          .join(", ")}
                        state={{ kind, label: live?.state ?? (term.running ? "Running" : "Idle") }}
                        onOpen={() => {
                          setTerminalPicker(false);
                          onAttachTerminal(term);
                        }}
                      />
                    );
                  })}
                </div>
              )}
              <Button
                variant="quiet"
                icon={Plus}
                onClick={() => {
                  setTerminalPicker(false);
                  onAddPane("terminal");
                }}
              >
                Add terminal pane
              </Button>
            </PopoverBody>
          </PopoverContent>
        </Popover>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <IconButton label="Add pane">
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
      </FramedBar>
      {rename && (
        <RenameItemDialog
          title="Rename workspace"
          initialName={rename.name}
          onConfirm={async (name) => onRenameWorkspace(rename.id, name)}
          onClose={() => setRename(null)}
        />
      )}
      {deleting && (
        <ConfirmDeleteDialog
          open
          onOpenChange={(open) => {
            if (!open) setDeleting(null);
          }}
          title={`Delete "${deleting.name}"?`}
          what="This removes the workspace layout. Your projects, threads and terminal sessions stay available."
          onConfirm={() => onDeleteWorkspace(deleting.id)}
        />
      )}
    </Surface>
  );
}
