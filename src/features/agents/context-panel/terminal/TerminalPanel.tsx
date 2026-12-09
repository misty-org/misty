// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { Columns2, Copy, Rows2, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Panel, PanelGroup, PanelResizeHandle } from "react-resizable-panels";
import { FramedBar, IconButton, Text } from "@misty/ui";
import { useTerminalStore, type TerminalTab } from "./terminal_store";
import { useTerminalLive } from "./terminal_live";
import { TerminalView } from "./TerminalView";
import "./terminal.css";

const noTabs: TerminalTab[] = [];

function stateDotClass(state: "idle" | "working" | "blocked" | "unknown" | undefined): string {
  if (state === "blocked") return "bg-amber-500";
  if (state === "working") return "bg-sky-500";
  return "bg-edge";
}

export default function TerminalPanel({ chat, folder }: { chat: string; folder: string }) {
  const tabs = useTerminalStore((state) => state.tabsByChat[chat] ?? noTabs);
  const activeId = useTerminalStore((state) => state.activeByChat[chat]);
  const newTab = useTerminalStore((state) => state.newTab);
  const closeTab = useTerminalStore((state) => state.closeTab);
  const splitTab = useTerminalStore((state) => state.splitTab);
  const closePane = useTerminalStore((state) => state.closePane);
  const live = useTerminalLive((state) => state.byId);
  const [copyMode, setCopyMode] = useState(false);

  useEffect(() => {
    if (!tabs.length) newTab(chat, folder);
  }, [tabs.length, chat, folder, newTab]);

  const active = tabs.find((tab) => tab.id === activeId) ?? tabs[tabs.length - 1];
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

  const panes = active.panes?.length ? active.panes : [{ id: active.id, folder: active.folder }];
  const direction = active.split === "vertical" ? "vertical" : "horizontal";

  return (
    <div className="terminal-panel flex min-h-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        start={
          <Text as="span" bare size="meta" tone="muted">
            {panes.length > 1 ? `${panes.length} panes` : active.title || "Shell"}
            {copyMode ? " · Copy mode" : ""}
          </Text>
        }
      >
        <IconButton
          label="Split horizontally"
          onClick={() => splitTab(chat, active.id, "horizontal")}
        >
          <Columns2 />
        </IconButton>
        <IconButton label="Split vertically" onClick={() => splitTab(chat, active.id, "vertical")}>
          <Rows2 />
        </IconButton>
        <IconButton
          label={copyMode ? "Exit copy mode" : "Copy mode"}
          onClick={() => setCopyMode((value) => !value)}
        >
          <Copy />
        </IconButton>
      </FramedBar>
      {panes.length === 1 ? (
        <TerminalView
          key={panes[0]!.id}
          id={panes[0]!.id}
          cwd={panes[0]!.folder}
          onCloseTab={closeActive}
        />
      ) : (
        <PanelGroup direction={direction} className="min-h-0 flex-1">
          {panes.map((pane, index) => {
            const info = live[pane.id];
            return (
              <div key={pane.id} className="contents">
                {index > 0 ? (
                  <PanelResizeHandle
                    className={
                      direction === "horizontal"
                        ? "w-px bg-edge hover:bg-ink-muted"
                        : "h-px bg-edge hover:bg-ink-muted"
                    }
                  />
                ) : null}
                <Panel minSize={20} className="flex min-h-0 min-w-0 flex-col">
                  <div className="flex h-7 shrink-0 items-center justify-between border-b border-edge px-2.5">
                    <span className="flex min-w-0 items-center gap-1.5">
                      <span
                        className={`h-2 w-2 shrink-0 rounded-full ${stateDotClass(info?.state)}`}
                      />
                      <Text as="span" bare size="meta" className="truncate">
                        {info?.agent || info?.title || `Pane ${index + 1}`}
                      </Text>
                      {info?.state === "blocked" ? (
                        <Text as="span" bare size="meta" tone="muted">
                          · Waiting
                        </Text>
                      ) : null}
                    </span>
                    <IconButton
                      label="Close pane"
                      size="sm"
                      onClick={() => closePane(chat, active.id, pane.id)}
                    >
                      <X />
                    </IconButton>
                  </div>
                  <div className="min-h-0 flex-1">
                    <TerminalView
                      id={pane.id}
                      cwd={pane.folder}
                      onCloseTab={() => closePane(chat, active.id, pane.id)}
                    />
                  </div>
                </Panel>
              </div>
            );
          })}
        </PanelGroup>
      )}
    </div>
  );
}
