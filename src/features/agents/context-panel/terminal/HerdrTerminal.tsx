import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  IconButton,
  Kbd,
  MenuItem,
  MenuSeparator,
  PaneLoading,
  RenameItemDialog,
  TerminalStart,
  TerminalWorkspaceBar,
  notify,
} from "@misty/ui";
import {
  Check,
  Ellipsis,
  FolderOpen,
  Laptop,
  LogOut,
  Pencil,
  SquareTerminal,
  X,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useShallow } from "zustand/react/shallow";
import { errorText } from "@/features/agents/context-panel/project_api";
import { folderName } from "@/features/agents/engines/engines_api";
import { claimShortcuts } from "@/features/shortcuts";
import { confirmAction } from "@/shared/lib/confirm_action";
import { chooseTerminalFolder } from "./choose_terminal_folder";
import { initialHerdrGrid, pixelArgs } from "./herdr_launch_grid";
import { openLinkedTerminal, startPrivateHerdr } from "./mode_launch";
import { recoverModeTabs, scratchTerminalLabel } from "./mode_sessions";
import { terminalSessionName } from "./mode_tabs";
import { clearTerminalSessionState, onTerminalClosed } from "./sessions";
import { terminalAPI, TERMINAL_GONE } from "./terminal_api";
import { modeTerminalKey, type TerminalPane } from "./terminal_store";
import {
  herdrClientId,
  selectHerdrClient,
  selectTerminalSurface,
  useTerminalSurface,
} from "./terminal_surface";
import { useTerminalLive } from "./terminal_live";
import { TerminalView } from "./TerminalView";

// Herdr, running locally under the PTY supervisor, owns all layout, keyboard,
// mouse and paste handling. No shell shortcuts or transcript projection here.
export function HerdrTerminal({
  scope,
  titleSlot,
  floating = false,
  tuiOnly = false,
  onChooseComputer,
  workbenchAction,
}: {
  scope: string;
  titleSlot?: HTMLElement | null;
  floating?: boolean;
  tuiOnly?: boolean;
  onChooseComputer?: () => void;
  workbenchAction?: ReactNode;
}) {
  const selection = useTerminalSurface((state) => state[scope]);
  const [clients, setClients] = useState<(TerminalPane & { shown?: boolean })[]>();
  // The host replays a live client label on attach. Never turn it into a
  // server name, a folder grant, a command, or a cross-Space setting.
  const labels = useTerminalLive(
    useShallow((state) =>
      Object.fromEntries((clients ?? []).map(({ id }) => [id, state.byId[id]?.customLabel])),
    ),
  );
  const [rename, setRename] = useState<string>();
  const [checkedClient, setCheckedClient] = useState<string>();
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const mounted = useRef(false);
  const stage = useRef<HTMLDivElement>(null);
  // Hub and Terminal can both be mounted. A selection that is new to this
  // viewer requires a fresh native inventory before offering a reconnect.
  const selected = clients?.find(({ id }) => id === selection?.client);
  // Entering the main Terminal view opens the TUI itself. A restored client,
  // intentional detach or disconnect must never cause a replacement launch.
  const direct = Boolean(
    titleSlot && !selection?.client && !selection?.detached && !clients?.length,
  );
  const checking =
    direct || !clients || (!!selection?.client && !selected && checkedClient !== selection.client);
  // A disconnect belongs to this folder. Don't silently jump to a different
  // project's live client just because it is next in the inventory.
  const ended =
    !checking && selection?.client && selection.folder !== undefined && !selected
      ? { id: selection.client, folder: selection.folder }
      : undefined;
  const active =
    checking || ended ? undefined : (selected ?? clients.find(({ shown }) => shown) ?? clients[0]);
  const current = active ?? ended;
  const label = active && labels[active.id];
  const detached = Boolean(
    selection?.detached || (selection?.client && selection.client !== active?.id),
  );
  const missing = Boolean(selection?.client && !selected && !ended && !checking);

  useEffect(() => {
    if (detached || rename !== active?.id) setRename(undefined);
  }, [detached, active?.id, rename]);

  useEffect(() => {
    // An inventory can pick the visible client before the person makes a
    // selection. Remember it now so a later detach or reorder cannot switch
    // projects. The folder comes only from this window's native inventory.
    if (!active || detached || selection?.folder !== undefined) return;
    if (useTerminalSurface.getState()[scope] === selection) selectHerdrClient(scope, active);
  }, [active, detached, scope, selection]);

  useLayoutEffect(() => {
    mounted.current = true;
    // Leave the platform's Command shortcuts available while xterm owns Ctrl+B,
    // Ctrl+C, Alt, arrows and the rest of the incoming terminal key stream.
    const release = claimShortcuts(stage.current!, (event) => !event.metaKey);
    return () => {
      mounted.current = false;
      release();
    };
  }, []);

  useEffect(() => {
    if (!checking) return;
    let disposed = false;
    const current = () =>
      !disposed && mounted.current && useTerminalSurface.getState()[scope] === selection;
    void terminalAPI
      .modeTabs(scope)
      .then(async (kept) => {
        if (!current()) return;
        recoverModeTabs(modeTerminalKey(scope), kept);
        const live = kept.filter(({ id, running }) => running && herdrClientId.test(id));
        if (direct && !live.length) {
          const grid = await initialHerdrGrid(stage.current);
          if (!current()) return;
          const pane = await startPrivateHerdr(scope, grid);
          if (!current()) return;
          setClients([pane]);
          selectHerdrClient(scope, pane);
          setError(null);
          return;
        }
        setCheckedClient(selection?.client);
        setError(null);
        setClients(live);
      })
      .catch((reason: unknown) => {
        if (current()) setError(errorText(reason));
      });
    return () => {
      disposed = true;
    };
  }, [scope, attempt, checking, direct, selection]);

  const forget = (pane: TerminalPane) => {
    if (!mounted.current) return;
    clearTerminalSessionState(pane.id);
    setClients((current) => current?.filter(({ id }) => id !== pane.id));
    if (active?.id === pane.id) {
      setCheckedClient(pane.id);
      selectHerdrClient(scope, pane);
    }
  };

  useEffect(() => {
    if (!clients?.length) return;
    return onTerminalClosed((id) => {
      const pane = clients.find((client) => client.id === id);
      if (pane) forget(pane);
    });
  });

  const run = async (action: () => Promise<void>) => {
    if (opening) return;
    setOpening(true);
    try {
      await action();
    } catch (reason) {
      if (mounted.current) notify({ tone: "error", message: errorText(reason) });
    } finally {
      if (mounted.current) setOpening(false);
    }
  };

  const select = (client: TerminalPane) => selectHerdrClient(scope, client);

  const launch = (folder: string | undefined) =>
    run(async () => {
      const stillHere = () => mounted.current && useTerminalSurface.getState()[scope] === selection;
      let pane: TerminalPane | undefined;
      if (folder !== undefined) {
        // Ctrl+B Q exits the client. An explicit reconnect opens another client
        // in the same approved root. A revoked grant must never be renewed here.
        let live = clients;
        if (ended?.folder === folder) {
          // Another view can have reattached since our host stopped. Query
          // this owner again before creating a second client for that root.
          const kept = await terminalAPI.modeTabs(scope);
          if (!stillHere()) return;
          live = kept.filter(
            ({ id, running }) => running && id !== ended.id && herdrClientId.test(id),
          );
          setClients(live);
        }
        const matches = live?.filter((client) => client.folder === folder);
        const existing = matches?.find(({ shown }) => shown) ?? matches?.[0];
        if (existing) return select(existing);
        const grid = await initialHerdrGrid(stage.current);
        if (!stillHere()) return;
        if (folder === "") {
          pane = await startPrivateHerdr(scope, grid);
        } else {
          pane = { id: "tui-" + crypto.randomUUID(), folder };
          await terminalAPI.open(
            pane.id,
            pane.folder,
            grid.cols,
            grid.rows,
            false,
            false,
            scope,
            ...pixelArgs(grid),
          );
        }
      } else {
        pane = await chooseTerminalFolder(scope, stillHere, "tui-", clients, stage.current);
      }
      if (!pane || !stillHere()) return;
      const next = pane;
      setClients((current) => [...(current ?? []).filter(({ id }) => id !== next.id), next]);
      select(next);
    });

  const close = (pane: TerminalPane) =>
    run(async () => {
      if (
        !(await confirmAction(
          "The local client will disconnect. Herdr manages the running panes.",
          "Close Herdr client?",
        )) ||
        !mounted.current
      )
        return;
      try {
        await terminalAPI.close(pane.id);
      } catch (reason) {
        if (errorText(reason) !== TERMINAL_GONE) throw reason;
      }
      forget(pane);
    });

  return (
    <section
      data-misty-herdr="true"
      data-herdr-portaled={titleSlot ? "" : undefined}
      aria-label="Herdr terminal"
      className="terminal-panel h-full min-w-0"
    >
      <TerminalWorkspaceBar
        value="herdr"
        titleSlot={titleSlot}
        choiceInTitle={floating}
        hideViewSwitch={tuiOnly}
        onChange={(next) => selectTerminalSurface(scope, next)}
        onChooseComputer={onChooseComputer}
        workbenchAction={active && !detached ? workbenchAction : undefined}
        session={
          current && {
            label: label || folderName(current.folder) || scratchTerminalLabel,
            full: terminalSessionName(current.folder, label),
            muted: true,
          }
        }
      >
        {current || (titleSlot && !checking) ? (
          <>
            {active && !detached && !titleSlot && (
              <>
                <span className="hidden @[420px]/terminal:inline-flex">
                  <Kbd size="micro">Ctrl+B</Kbd>
                </span>
                <IconButton
                  label="Detach Herdr"
                  onClick={() => selectHerdrClient(scope, active, true)}
                >
                  <LogOut />
                </IconButton>
              </>
            )}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <IconButton label="Herdr sessions" disabled={opening}>
                  <Ellipsis />
                </IconButton>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                {clients?.map((client) => (
                  <MenuItem
                    key={client.id}
                    label={terminalSessionName(client.folder, labels[client.id])}
                    icon={client.id === active?.id && !detached ? Check : SquareTerminal}
                    onSelect={() => select(client)}
                  />
                ))}
                {clients?.length ? <MenuSeparator /> : null}
                {titleSlot && onChooseComputer && (
                  <MenuItem icon={Laptop} label="Choose computer" onSelect={onChooseComputer} />
                )}
                {!clients?.some((client) => client.folder === "") && (
                  <MenuItem
                    icon={SquareTerminal}
                    label="Start Herdr"
                    onSelect={() => void launch("")}
                  />
                )}
                <MenuItem
                  icon={FolderOpen}
                  label="Open folder"
                  onSelect={() => void launch(undefined)}
                />
                {active && (
                  <MenuItem
                    icon={SquareTerminal}
                    label={
                      active.folder ? "New shell in this project" : "New shell in private folder"
                    }
                    onSelect={() =>
                      void run(async () => {
                        await openLinkedTerminal(scope, active.folder, () => mounted.current);
                      })
                    }
                  />
                )}
                {active && !detached && (
                  <MenuItem
                    icon={Pencil}
                    label="Rename Herdr session"
                    onSelect={() => setRename(active.id)}
                  />
                )}
                {active && !detached && titleSlot && (
                  <MenuItem
                    icon={LogOut}
                    label="Detach Herdr"
                    onSelect={() => selectHerdrClient(scope, active, true)}
                  />
                )}
                {active && (
                  <MenuItem
                    icon={X}
                    label="Close Herdr client"
                    onSelect={() => void close(active)}
                  />
                )}
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        ) : null}
      </TerminalWorkspaceBar>
      <div
        ref={stage}
        data-herdr-stage=""
        className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
      >
        {checking ? (
          <PaneLoading
            label={direct ? "Opening Herdr" : "Checking Herdr sessions"}
            what={direct ? "Herdr" : "Herdr sessions"}
            error={
              error?.includes("running Misty host needs an update to start Herdr")
                ? "The local host needs an update. Try again after the update, or switch to Shells to use a linked project."
                : error
            }
            onRetry={() => {
              setError(null);
              setAttempt((n) => n + 1);
            }}
          />
        ) : active && !detached ? (
          <TerminalView
            key={active.id}
            id={active.id}
            cwd={active.folder}
            modeScope={scope}
            attachOnly
            focused
            onGone={() => forget(active)}
            onCloseTab={() => void close(active)}
          />
        ) : active ? (
          <EmptyState
            icon={SquareTerminal}
            title={
              missing ? "Previous Herdr session unavailable" : "Herdr is running in the background"
            }
            explain={missing}
            line={
              missing
                ? `Reattach to ${terminalSessionName(active.folder, label)} or choose another session.`
                : undefined
            }
            action={{ label: "Reattach", onClick: () => select(active) }}
          />
        ) : (
          <TerminalStart
            herdr
            busy={opening}
            reconnect={
              ended
                ? { folder: ended.folder, onSelect: () => void launch(ended.folder) }
                : undefined
            }
            onStart={() => void launch("")}
            onOpenFolder={() => void launch(undefined)}
          />
        )}
      </div>
      {active && rename === active.id && !detached && (
        <RenameItemDialog
          key={rename}
          title="Rename Herdr session"
          initialName={labels[rename] ?? ""}
          optional
          onClose={() => setRename(undefined)}
          onConfirm={(name) => terminalAPI.label(scope, rename, name)}
        />
      )}
    </section>
  );
}
