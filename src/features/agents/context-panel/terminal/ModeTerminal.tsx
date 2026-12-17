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
  TerminalWorkspaceBar,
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
  Rows2,
  Terminal,
} from "lucide-react";
import {
  lazy,
  Suspense,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { usePairedSelection } from "./paired_selection";
import { cycleTerminal } from "./terminal_groups";
import { TerminalTabs } from "./TerminalTabs";
import { useModeTerminalTabs } from "./mode_tabs";
import { confirmAction } from "@/shared/lib/confirm_action";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { errorText } from "@/features/agents/context-panel/project_api";
import {
  canChooseComputer,
  openLinkedTerminal,
  openScratchTerminal,
  openTerminalFolder,
} from "./mode_launch";
import { HerdrLaunchFrame, useOpenLinkedHerdr } from "./HerdrLaunchFrame";
import { HerdrTerminal } from "./HerdrTerminal";
import { selectTerminalSurface, useTerminalSurface } from "./terminal_surface";
import { TerminalPanePicker, type TerminalPickerView } from "./TerminalPanePicker";
import { adjacentPane, cycle, readTerminalChord, type TerminalCommand } from "./mode_keys";
import { TerminalTiles } from "./TerminalTiles";
import { useTerminalChat } from "./TerminalChat";
import { QuickCommandsButton, ShellQuickCommands } from "./ShellQuickCommands";
import { ShellIdentityItems } from "./ShellIdentityItems";
import { terminalAPI } from "./terminal_api";
import { useTerminalLive } from "./terminal_live";
import { modeTerminalKey, terminalPanes, useTerminalStore } from "./terminal_store";
import {
  addSplit,
  editLayout,
  endModePane,
  layoutFor,
  newModePaneId,
  recoverModeTabs,
  rememberLayout,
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
const PairedTerminal = lazy(() => import("./PairedTerminal"));
export { useModeTerminalTabs, openLinkedTerminal, openScratchTerminal, openTerminalFolder };
interface ModeTerminalProps {
  scope: string;
  floating?: boolean;
  tuiOnly?: boolean;
  titleSlot?: HTMLElement | null;
  workbenchAction?: ReactNode;
}
export function ModeTerminal({ scope, floating = false, tuiOnly = false, workbenchAction, titleSlot }: ModeTerminalProps) {
  if (!hasTauriInternals()) return <EmptyState icon={Terminal} title="Open Misty on desktop to use a local terminal" />;
  return <TerminalWorkspace key={scope} scope={scope} titleSlot={floating ? undefined : titleSlot} floating={floating} tuiOnly={tuiOnly} workbenchAction={floating ? undefined : workbenchAction} />;
}
function TerminalWorkspace({ scope, floating, tuiOnly, workbenchAction, titleSlot }: ModeTerminalProps) {
  const storedView = useTerminalSurface((s) => s[scope]?.view ?? (floating ? "shells" : "herdr"));
  const view = tuiOnly ? "herdr" : storedView;
  const { picking, setPicking, shell, setShell } = usePairedSelection(scope);
  const shells = useTerminalStore((state) =>
    Boolean(state.tabsByChat[modeTerminalKey(scope)]?.length),
  );
  const detached = useTerminalSurface((state) => state[scope]?.shellsDetached);
  const personal = !floating && canChooseComputer(scope);
  const choose = personal ? () => setPicking(true) : undefined;
  return (
    <HerdrLaunchFrame picking={picking} shells={view === "shells" && !shell} portaled={!!titleSlot}>
      {(!shell || !personal) &&
        (view === "herdr" ? (
          <HerdrTerminal
            scope={scope}
            titleSlot={titleSlot}
            onChooseComputer={choose}
            floating={floating}
            tuiOnly={tuiOnly}
            workbenchAction={workbenchAction}
          />
        ) : (
          <ShellQuickCommands scope={scope} blocked={picking || !!detached}>
            <TerminalWorkspaceBar
              value={view}
              choiceInTitle={floating}
              onChange={(next) => selectTerminalSurface(scope, next)}
              onChooseComputer={choose}
              workbenchAction={shells && !detached ? workbenchAction : undefined}
            >
              <QuickCommandsButton />
            </TerminalWorkspaceBar>
            <LocalTerminals scope={scope} />
          </ShellQuickCommands>
        ))}
      {personal && (picking || shell) ? (
        <Suspense fallback={null}>
          <PairedTerminal
            scope={scope}
            shell={shell}
            picking={picking}
            onPick={setPicking}
            onSelect={setShell}
          />
        </Suspense>
      ) : null}
    </HerdrLaunchFrame>
  );
}
function LocalTerminals({ scope }: { scope: string }) {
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
  const openHerdr = useOpenLinkedHerdr(scope, detached ? undefined : focusId);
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

  useEffect(() => {
    if (useTerminalStore.getState().tabsByChat[chat]) return;
    let cancelled = false;
    void terminalAPI
      .modeTabs(scope)
      .then((kept) => {
        if (!cancelled) recoverModeTabs(chat, kept);
      })
      .catch((reason: unknown) => {
        if (!cancelled) notify({ tone: "error", message: errorText(reason) });
      });
    return () => {
      cancelled = true;
    };
  }, [chat, scope]);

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
      className="terminal-panel h-full min-w-0"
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
                  icon={Terminal}
                  label={focused.folder ? "Open project in Herdr" : "Open private folder in Herdr"}
                  disabled={opening}
                  onSelect={() => void launch(() => openHerdr(focused.folder))}
                />
                <MenuItem
                  icon={Search}
                  label="Switch terminal"
                  shortcut="Ctrl+B W"
                  onSelect={() => setPicker("switch")}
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
