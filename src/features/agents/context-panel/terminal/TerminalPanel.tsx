// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { useCallback, useEffect } from "react";
import { useTerminalStore, type TerminalTab } from "./terminal_store";
import { TerminalView } from "./TerminalView";
import "./terminal.css";

const noTabs: TerminalTab[] = [];

export default function TerminalPanel({ chat, folder }: { chat: string; folder: string }) {
  const tabs = useTerminalStore((state) => state.tabsByChat[chat] ?? noTabs);
  const activeId = useTerminalStore((state) => state.activeByChat[chat]);
  const newTab = useTerminalStore((state) => state.newTab);
  const closeTab = useTerminalStore((state) => state.closeTab);

  useEffect(() => {
    if (!tabs.length) newTab(chat, folder);
  }, [tabs.length, chat, folder, newTab]);

  const active = tabs.find((tab) => tab.id === activeId) ?? tabs[tabs.length - 1];
  const closeActive = useCallback(() => {
    if (active) closeTab(chat, active.id);
  }, [active, closeTab, chat]);

  return (
    <div className="terminal-panel">
      {active ? (
        <TerminalView key={active.id} id={active.id} cwd={active.folder} onCloseTab={closeActive} />
      ) : (
        <div className="terminal-view" />
      )}
    </div>
  );
}
