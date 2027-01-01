import {
  ArrowLeft,
  ArrowRight,
  Columns2,
  Copy,
  Ellipsis,
  Equal,
  Plus,
  Rows2,
  X,
} from "lucide-react";
import { Fragment, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  SplitHandle,
  SplitPane,
  SplitPanes,
  TerminalPaneBar,
  type SplitPanesHandle,
} from "@misty-ui/desktop";
import { claimShortcuts } from "@features/settings/shortcuts";
import {
  terminalPanes,
  terminalsInTabs,
  useTerminalStore,
  type TerminalTab,
} from "./terminalStore";
import { terminalAPI } from "./terminalApi";
import {
  activatePane,
  activePaneId,
  cycleTerminal,
  paneSizes,
  rememberPaneSizes,
} from "./terminalGroups";
import { chatTerminalKey, isTerminalFindKey, scrollTerminalKey } from "./modeKeys";
import { isMacPlatform } from "./links";
import { useTerminalLive } from "./terminalLive";
import { TerminalView } from "./TerminalView";
import "./terminal.css";

const noTabs: TerminalTab[] = [];

function inShell(event: KeyboardEvent) {
  return (
    event.target instanceof Element &&
    event.target.closest(".terminal-host") &&
    !event.target.closest('[hidden], [inert], [aria-hidden="true"]')
  );
}

export default function TerminalPanel({ chat, folder }: { chat: string; folder: string }) {
  const tabs = useTerminalStore((state) => state.tabsByChat[chat] ?? noTabs);
  const activeId = useTerminalStore((state) => state.activeByChat[chat]);
  const newTab = useTerminalStore((state) => state.newTab);
  const closeTab = useTerminalStore((state) => state.closeTab);
  const splitTab = useTerminalStore((state) => state.splitTab);
  const closePane = useTerminalStore((state) => state.closePane);
  const live = useTerminalLive((state) => state.byId);
  const [copyPane, setCopyPane] = useState<string>();
  const group = useRef<SplitPanesHandle>(null);
  const panel = useRef<HTMLDivElement>(null);
  const afterMenu = useRef<(() => void) | null>(null);

  const [checked, setChecked] = useState<string>();
  const place = `${chat}\n${folder}`;
  useEffect(() => {
    let active = true;
    void terminalAPI
      .list()
      .then((kept) => {
        if (!active) return;
        const store = useTerminalStore.getState();
        const open = terminalsInTabs(store.tabsByChat);
        for (const item of kept)
          if (item.folder === folder && !open.has(item.id))
            store.reopenTab(chat, item.id, item.folder);
      })
      .catch(() => undefined)
      .finally(() => {
        if (active) setChecked(place);
      });
    return () => {
      active = false;
    };
  }, [chat, folder, place]);
  // Shells still running come back first. Without any, or once the last one ends, a fresh one opens.
  useEffect(() => {
    if (checked === place && !tabs.length) newTab(chat, folder);
  }, [checked, place, tabs.length, chat, folder, newTab]);

  const active = tabs.find((tab) => tab.id === activeId) ?? tabs[tabs.length - 1];
  const focusId = active && activePaneId(active);
  useEffect(() => {
    setCopyPane(undefined);
    afterMenu.current = null;
  }, [chat, active?.id, focusId]);
  useLayoutEffect(() => {
    const root = panel.current;
    if (!root) return;
    return claimShortcuts(root, (event) =>
      Boolean(
        inShell(event) &&
        (chatTerminalKey(event) || isTerminalFindKey(event) || scrollTerminalKey(event)),
      ),
    );
  }, [chat, active?.id]);
  const closeActive = useCallback(() => {
    if (active) closeTab(chat, active.id);
  }, [active, closeTab, chat]);

  if (!active) {
    return (
      <div className="terminal-panel">
        <div className="terminal-view" />
      </div>
    );
  }

  const panes = terminalPanes(active);
  const copyMode = panes.some((pane) => pane.id === copyPane);
  const direction = active.split === "vertical" ? "vertical" : "horizontal";
  const sizes = paneSizes(active);
  const equalize = () => group.current?.setLayout(panes.map(() => 100 / panes.length));
  const paneActions = {
    split: (axis: "horizontal" | "vertical") => splitTab(chat, active.id, axis),
    equalize: panes.length > 1 ? equalize : undefined,
  };
  const mac = isMacPlatform();
  const canCycle = panes.length > 1 || tabs.length > 1;
  const start = () => newTab(chat, active.folder);

  return (
    <div
      ref={panel}
      className="terminal-panel h-full min-h-0 min-w-0 flex-1 overflow-hidden"
      onKeyDownCapture={(event) => {
        if (!inShell(event.nativeEvent) || event.defaultPrevented) return;
        const key = chatTerminalKey(event.nativeEvent);
        if (!key) return;
        event.preventDefault();
        event.stopPropagation();
        if (event.repeat) return;
        if (key === "new") start();
        else if (key === "cycleNext" || key === "cyclePrevious")
          cycleTerminal(chat, key === "cycleNext" ? 1 : -1);
        else splitTab(chat, active.id, key);
      }}
    >
      <TerminalPaneBar
        title={
          copyMode
            ? "Copy mode"
            : panes.length > 1
              ? `${panes.length} panes`
              : active.title || "Shell"
        }
      >
        <IconButton
          label="Split horizontally"
          shortcut={mac ? "Cmd+D" : undefined}
          onClick={() => splitTab(chat, active.id, "horizontal")}
        >
          <Columns2 />
        </IconButton>
        <IconButton
          label="Split vertically"
          shortcut={mac ? "Cmd+Shift+D" : undefined}
          onClick={() => splitTab(chat, active.id, "vertical")}
        >
          <Rows2 />
        </IconButton>
        <IconButton
          label={copyMode ? "Exit copy mode" : "Copy mode"}
          onClick={() => setCopyPane(copyMode ? undefined : focusId)}
        >
          <Copy />
        </IconButton>
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <IconButton label="Terminal actions">
              <Ellipsis />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent
            align="end"
            onCloseAutoFocus={(event) => {
              const action = afterMenu.current;
              if (!action) return;
              event.preventDefault();
              afterMenu.current = null;
              action();
            }}
          >
            <MenuItem
              icon={Plus}
              label="New terminal"
              shortcut={mac ? "Cmd+N" : undefined}
              onSelect={() => {
                afterMenu.current = start;
              }}
            />
            <MenuItem
              icon={ArrowLeft}
              label="Previous terminal"
              disabled={!canCycle}
              shortcut={mac ? "Cmd+Shift+[" : "Ctrl+Alt+["}
              onSelect={() => {
                afterMenu.current = () => cycleTerminal(chat, -1);
              }}
            />
            <MenuItem
              icon={ArrowRight}
              label="Next terminal"
              disabled={!canCycle}
              shortcut={mac ? "Cmd+Shift+]" : "Ctrl+Alt+]"}
              onSelect={() => {
                afterMenu.current = () => cycleTerminal(chat, 1);
              }}
            />
            {panes.length > 1 ? (
              <MenuItem icon={Equal} label="Equalize pane sizes" onSelect={equalize} />
            ) : null}
          </DropdownMenuContent>
        </DropdownMenu>
      </TerminalPaneBar>
      {panes.length === 1 ? (
        <TerminalView
          key={panes[0]!.id}
          id={panes[0]!.id}
          cwd={panes[0]!.folder}
          focused
          paneActions={paneActions}
          copyMode={copyMode}
          onExitCopyMode={() => setCopyPane(undefined)}
          onCloseTab={closeActive}
        />
      ) : (
        <SplitPanes
          key={active.id}
          ref={group}
          direction={direction}
          onLayout={(next) => rememberPaneSizes(chat, active.id, next)}
          className="h-full min-h-0 min-w-0 flex-1 overflow-hidden"
        >
          {panes.map((pane, index) => {
            const info = live[pane.id];
            const focus = () => activatePane(chat, active.id, pane.id);
            return (
              <Fragment key={pane.id}>
                {index > 0 ? (
                  <SplitHandle
                    direction={direction}
                    label="Resize terminal panes"
                    seam
                    onDoubleClick={equalize}
                  />
                ) : null}
                <SplitPane
                  order={index}
                  defaultSize={sizes?.[index] ?? 100 / panes.length}
                  minSize={Math.min(20, 80 / panes.length)}
                  className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden"
                >
                  <TerminalPaneBar
                    title={info?.agent || info?.title || `Pane ${index + 1}`}
                    state={info?.state}
                    focused={focusId === pane.id}
                    onFocusPane={focus}
                  >
                    <IconButton
                      label="Close pane"
                      onClick={() => closePane(chat, active.id, pane.id)}
                    >
                      <X />
                    </IconButton>
                  </TerminalPaneBar>
                  <TerminalView
                    id={pane.id}
                    cwd={pane.folder}
                    focused={focusId === pane.id}
                    paneActions={paneActions}
                    copyMode={pane.id === copyPane}
                    onActivate={focus}
                    onExitCopyMode={() => setCopyPane(undefined)}
                    onCloseTab={() => closePane(chat, active.id, pane.id)}
                  />
                </SplitPane>
              </Fragment>
            );
          })}
        </SplitPanes>
      )}
    </div>
  );
}
