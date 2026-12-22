import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  IconButton,
  MenuItem,
  MenuSeparator,
  RenameItemDialog,
  TerminalStart,
  Text,
  notify,
} from "@misty/ui";
import {
  Columns2,
  Copy,
  Ellipsis,
  Equal,
  FolderOpen,
  LogOut,
  Keyboard,
  Search,
  Pencil,
  Plus,
  RefreshCw,
  Rows2,
  Terminal,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { cycleTerminal } from "./terminal_groups";
import { TerminalTabs } from "./TerminalTabs";
import { useModeTerminalTabs } from "./mode_tabs";
import { confirmAction } from "@/shared/lib/confirm_action";
import { errorText } from "@/features/agents/context-panel/project_api";
import { openLinkedTerminal, openScratchTerminal, openTerminalFolder } from "./mode_launch";
import { selectTerminalSurface, useTerminalSurface } from "./terminal_surface";
import { TerminalPanePicker, type TerminalPickerView } from "./TerminalPanePicker";
import { adjacentPane, cycle, readTerminalChord, type TerminalCommand } from "./mode_keys";
import { TerminalTiles } from "./TerminalTiles";
import { useTerminalChat } from "./TerminalChat";
import { ShellIdentityItems } from "./ShellIdentityItems";
import { terminalAPI, type KeptTerminal } from "./terminal_api";
import { useTerminalLive } from "./terminal_live";
import { modeTerminalKey, terminalPanes, useTerminalStore } from "./terminal_store";
import {
  addSplit,
  editLayout,
  endModePane,
  layoutFor,
  newModePaneId,
  rememberLayout,
  syncLiveModeTabs,
} from "./mode_sessions";
import {
  equalizePaneSizes,
  focusPane,
  paneIds,
  resizeFocused,
  setRatioAt,
  swapPanes,
  type Direction,
  type Navigation,
  type TileLayout,
} from "./tile_layout";

export function LocalTerminals({
  scope,
  active: isVisible = true,
}: {
  scope: string;
  active?: boolean;
}) {
  const chat = modeTerminalKey(scope);
  const { tabs, activeId, select } = useModeTerminalTabs(scope);
  const stored = useTerminalStore((s) => s.tabsByChat[chat]);
  const active = stored?.find((tab) => tab.id === activeId);
  const [opening, setOpening] = useState(false);
  const detached = useTerminalSurface((s) => s[scope]?.shellsDetached === true);
  const setDetached = (next: boolean) => selectTerminalSurface(scope, "shells", next);
  const [copyPane, setCopyPane] = useState<string | null>(null);
  const [command, setCommand] = useState<TerminalCommand>(null);
  const [picker, setPicker] = useState<TerminalPickerView>();
  const focusedTab = tabs.find((tab) => tab.id === activeId);
  const focusId = focusedTab?.focusedId;
  const presentation = useTerminalChat(scope, detached || copyPane ? undefined : focusedTab);
  useEffect(() => {
    setCopyPane(null);
    setCommand(null);
  }, [focusId, detached]);
  const [rename, setRename] = useState<{ kind: "tab" | "pane"; id: string; name: string } | null>(
    null,
  );
  const root = useRef<HTMLDivElement>(null);
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const wasVisible = useRef(isVisible);
  const syncSessions = useCallback(
    async (announce = false) => {
      try {
        const scopedRaw = await terminalAPI.modeTabs(scope);
        const scoped = Array.isArray(scopedRaw) ? scopedRaw : [];
        const allRaw =
          typeof terminalAPI.list === "function"
            ? await Promise.resolve(terminalAPI.list()).catch(() => [] as KeptTerminal[])
            : [];
        if (!mounted.current) return;
        const seen = new Set(scoped.map((item) => item.id));
        const merged = [
          ...scoped,
          ...(Array.isArray(allRaw) ? allRaw.filter((item) => !seen.has(item.id)) : []),
        ];
        syncLiveModeTabs(chat, merged);
        if (announce) notify({ message: "Synced live terminal sessions." });
      } catch (reason: unknown) {
        if (mounted.current) notify({ tone: "error", message: errorText(reason) });
      }
    },
    [chat, scope],
  );

  useEffect(() => {
    const becameVisible = isVisible && !wasVisible.current;
    wasVisible.current = isVisible;
    if (!isVisible) return;
    if (!becameVisible && useTerminalStore.getState().tabsByChat[chat]) return;
    void syncSessions(false);
  }, [chat, isVisible, syncSessions]);

  useEffect(() => {
    if (stored) rememberLayout(chat, stored, activeId);
  }, [chat, stored, activeId]);

  const launch = async (work: () => Promise<unknown>) => {
    if (opening) return;
    setOpening(true);
    try {
      await work();
    } catch (reason) {
      if (mounted.current) notify({ tone: "error", message: errorText(reason) });
    } finally {
      if (mounted.current) setOpening(false);
    }
  };
  const open = () => launch(() => openTerminalFolder(scope, () => mounted.current));
  const start = () => launch(() => openScratchTerminal(scope, () => mounted.current));

  if (!active) return <TerminalStart busy={opening} onStart={start} onOpenFolder={open} />;

  if (detached)
    return (
      <EmptyState
        icon={Terminal}
        title="Terminals are running in the background"
        action={{ label: "Reattach", onClick: () => setDetached(false) }}
      />
    );

  const panes = terminalPanes(active);
  const layout = layoutFor(active);
  const focused = panes.find((pane) => pane.id === layout.focus)!;
  const duplicate = (folder = focused.folder) =>
    launch(() => openLinkedTerminal(scope, folder, () => mounted.current));
  const edit = (fn: (l: TileLayout) => TileLayout) => editLayout(chat, active.id, fn);
  const focus = (id: string) => edit((l) => focusPane(l, id));
  const zoom = (id: string) => {
    if (panes.length > 1) edit((l) => ({ ...focusPane(l, id), zoomed: !l.zoomed }));
  };
  const split = (direction: Direction, source = focused) =>
    launch(async () => {
      const tab = useTerminalStore.getState().tabsByChat[chat]?.find((t) => t.id === active.id);
      if (!tab || !terminalPanes(tab).some((p) => p.id === source.id)) return;
      const id = newModePaneId(source.folder);
      await terminalAPI.open(id, source.folder, 100, 30, false, false, scope);
      addSplit(chat, active.id, source.id, { id, folder: source.folder }, direction);
    });
  const close = async (tabId: string, paneId?: string) => {
    const tab = stored?.find((entry) => entry.id === tabId);
    if (!tab) return;
    const ids = paneId ? [paneId] : paneIds(layoutFor(tab).root);
    const prompt =
      ids.length === 1
        ? "This stops the shell and any running commands."
        : `This stops all ${ids.length} shells in this tab and their running commands.`;
    if (
      !(await confirmAction(prompt, ids.length === 1 ? "Close terminal?" : "Close terminal tab?"))
    )
      return;
    try {
      for (const id of ids) {
        if (!mounted.current) break;
        await endModePane(chat, tabId, id);
      }
    } catch (reason) {
      if (mounted.current) notify({ tone: "error", message: errorText(reason) });
    }
  };
  const renameTab = (id = active.id) => {
    const tab = stored?.find((entry) => entry.id === id);
    if (tab) setRename({ kind: "tab", id, name: tab.title ?? "" });
  };
  const renamePane = (id = focused.id) =>
    setRename({
      kind: "pane",
      id,
      name: useTerminalLive.getState().byId[id]?.customLabel ?? "",
    });
  const move = (nav: Navigation, swap: boolean) => {
    if (command === "resize") {
      edit((l) => resizeFocused(l, nav));
      return;
    }
    const other = adjacentPane(root.current, layout, nav);
    if (!other) return;
    if (swap) edit((l) => swapPanes(l, focused.id, other));
    else focus(other);
  };

  const keyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const chord = readTerminalChord(event, command, setCommand);
    if (!chord) return;
    const { key, direction } = chord;
    if (direction) {
      move(direction, event.shiftKey);
      return;
    }
    if (command === "resize") return;
    if ((key === "w" || key === "g") && !event.shiftKey) setPicker("switch");
    else if (key === "?") setPicker("help");
    else if (key === "[") setCopyPane(focused.id);
    else if (key === "v") void split("horizontal");
    else if (key === "-") void split("vertical");
    else if (key === "z") zoom(focused.id);
    else if (key === "=" && !layout.zoomed) edit(equalizePaneSizes);
    else if (key === "r" && panes.length > 1 && !layout.zoomed) setCommand("resize");
    else if (key === "x") void close(active.id, event.shiftKey ? undefined : focused.id);
    else if (key === "c") void duplicate();
    else if (key === "t" && event.shiftKey) renameTab();
    else if (key === "p" && event.shiftKey) renamePane();
    else if (key === "q") setDetached(true);
    else if (key === "cycleNext" || key === "cyclePrevious")
      cycleTerminal(chat, key === "cycleNext" ? 1 : -1);
    else if (key === "tab") focus(cycle(paneIds(layout.root), focused.id, event.shiftKey));
    else if (key === "n" || key === "p")
      select(
        cycle(
          tabs.map((t) => t.id),
          active.id,
          key === "p",
        ),
      );
    else if (/^[1-9]$/.test(key) && tabs[Number(key) - 1]) select(tabs[Number(key) - 1]!.id);
  };

  return (
    <div
      ref={root}
      className="terminal-panel h-full min-w-0 bg-pane"
      onKeyDownCapture={keyDown}
      onBlurCapture={(event) => {
        if (
          command &&
          (!(event.relatedTarget instanceof Node) ||
            !event.currentTarget.contains(event.relatedTarget))
        )
          setCommand(null);
      }}
    >
      <TerminalTabs
        host={picker || copyPane || command || rename ? null : root}
        chat={chat}
        tabs={tabs}
        opening={opening}
        onRename={renameTab}
        onDuplicate={duplicate}
        active={active.id}
        onSelect={select}
        onClose={(id) => void close(id)}
        after={
          <IconButton label="New terminal" disabled={opening} onClick={start}>
            <Plus />
          </IconButton>
        }
        end={
          <>
            {!copyPane && presentation.control}
            <IconButton
              label={copyPane ? "Exit copy mode" : "Copy mode"}
              shortcut={copyPane ? undefined : "Ctrl+B ["}
              onClick={() => setCopyPane(copyPane ? null : focused.id)}
            >
              <Copy />
            </IconButton>
            <IconButton
              label="Split right"
              shortcut={copyPane ? undefined : "Ctrl+B V"}
              disabled={opening}
              onClick={() => void split("horizontal")}
            >
              <Columns2 />
            </IconButton>
            <IconButton
              label="Split down"
              shortcut={copyPane ? undefined : "Ctrl+B -"}
              disabled={opening}
              onClick={() => void split("vertical")}
            >
              <Rows2 />
            </IconButton>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <IconButton label="Terminal actions">
                  <Ellipsis />
                </IconButton>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <MenuItem
                  icon={FolderOpen}
                  label="Open folder"
                  disabled={opening}
                  onSelect={() => void open()}
                />
                <MenuItem
                  icon={Plus}
                  label={focused.folder ? "New tab in this folder" : "New tab in private folder"}
                  onSelect={() => void duplicate()}
                />
                <MenuItem
                  icon={Search}
                  label="Switch terminal"
                  shortcut="Ctrl+B W"
                  onSelect={() => setPicker("switch")}
                />
                <MenuItem
                  icon={RefreshCw}
                  label="Sync live sessions"
                  onSelect={() => void syncSessions(true)}
                />
                <MenuItem
                  icon={Keyboard}
                  label="Terminal shortcuts"
                  shortcut="Ctrl+B ?"
                  onSelect={() => setPicker("help")}
                />
                {panes.length > 1 && !layout.zoomed ? (
                  <MenuItem
                    icon={Equal}
                    label="Equalize pane sizes"
                    shortcut={copyPane ? undefined : "Ctrl+B ="}
                    onSelect={() => edit(equalizePaneSizes)}
                  />
                ) : null}
                <MenuItem icon={Pencil} label="Rename tab" onSelect={() => renameTab()} />
                <MenuItem icon={Pencil} label="Rename pane" onSelect={() => renamePane()} />
                <ShellIdentityItems {...presentation.actions} />
                <MenuSeparator />
                <MenuItem
                  icon={LogOut}
                  label="Detach terminals"
                  onSelect={() => setDetached(true)}
                />
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        }
      />
      {command ? (
        <Text size="meta" tone="muted" className="px-3 py-1" wrap>
          {command === "resize"
            ? "Resize with the arrow keys. Press Escape to finish."
            : "W switch, V split right, – split down, H J K L focus, ? shortcuts"}
        </Text>
      ) : null}
      <TerminalTiles
        key={active.id}
        scope={scope}
        panes={panes}
        focus={focused.id}
        copyPane={copyPane}
        projection={presentation.view}
        actions={presentation.actions}
        onCycle={(back) => focus(cycle(paneIds(layout.root), focused.id, back))}
        onExitCopyMode={() => setCopyPane(null)}
        zoomed={Boolean(layout.zoomed)}
        node={layout.zoomed ? { id: focused.id } : layout.root}
        onFocus={focus}
        onZoom={zoom}
        opening={opening}
        onSplit={split}
        onRename={renamePane}
        onEqualize={() => edit(equalizePaneSizes)}
        onClose={(id) => void close(active.id, id)}
        onResize={(path, ratio) => edit((l) => ({ ...l, root: setRatioAt(l.root, path, ratio) }))}
      />
      {picker ? (
        <TerminalPanePicker
          view={picker}
          chat={chat}
          focused={focused.id}
          root={root}
          onClose={() => setPicker(undefined)}
          onSelect={select}
        />
      ) : null}
      {rename ? (
        <RenameItemDialog
          key={rename.id}
          title={rename.kind === "tab" ? "Rename tab" : "Rename pane"}
          initialName={rename.name}
          optional
          onClose={() => setRename(null)}
          onConfirm={async (name) => {
            if (rename.kind === "tab") useTerminalStore.getState().renameTab(chat, rename.id, name);
            else await terminalAPI.label(scope, rename.id, name);
          }}
        />
      ) : null}
    </div>
  );
}
