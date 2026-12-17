import { useShallow } from "zustand/react/shallow";
import { folderName } from "@/features/agents/engines/engines_api";
import { useTerminalLive } from "./terminal_live";
import {
  modeTerminalKey,
  terminalPanes,
  useTerminalStore,
  type TerminalTab,
} from "./terminal_store";
import { layoutFor, scratchTerminalLabel } from "./mode_sessions";
import { revealLocalShell } from "./paired_selection";
import { selectTerminalSurface, useTerminalSurface } from "./terminal_surface";
import { paneIds } from "./tile_layout";

const noTabs: TerminalTab[] = [];

/** One label for tab search, hover and the accessible name, including renamed siblings. */
export function terminalSessionName(folder: string, label?: string | null) {
  const location = folder || scratchTerminalLabel;
  return label && label !== location && label !== folderName(folder)
    ? `${label}, ${location}`
    : location;
}

export function useModeTerminalTabs(scope: string) {
  const chat = modeTerminalKey(scope);
  const stored = useTerminalStore((s) => s.tabsByChat[chat] ?? noTabs);
  const selected = useTerminalStore((s) => s.activeByChat[chat]);
  const live = useTerminalLive(
    useShallow((s) =>
      Object.fromEntries(stored.flatMap(terminalPanes).map(({ id }) => [id, s.byId[id]])),
    ),
  );
  const tabs = stored.map((tab) => {
    const layout = layoutFor(tab);
    const ids = paneIds(layout.root);
    const pane = terminalPanes(tab).find((entry) => entry.id === layout.focus) ?? tab;
    const info = live[pane.id];
    const waiting = ids.filter((id) => live[id]?.state === "blocked").length;
    const state = waiting
      ? "blocked"
      : ids.some((id) => live[id]?.state === "working")
        ? "working"
        : (info?.state ?? "unknown");
    return {
      id: tab.id,
      folder: pane.folder,
      paneIds: ids,
      waiting,
      focusedId: pane.id,
      state,
      agent: info?.agent ?? undefined,
      title:
        tab.title ||
        info?.customLabel ||
        info?.title ||
        (pane.folder ? folderName(pane.folder) : scratchTerminalLabel),
    };
  });
  const activeId = tabs.find((tab) => tab.id === selected)?.id ?? tabs.at(-1)?.id;
  const surface = useTerminalSurface((s) => s[scope]?.view);
  const showShells = () => selectTerminalSurface(scope, "shells");
  const showHerdr = () => selectTerminalSurface(scope, "herdr");
  const select = (id: string) => {
    const store = useTerminalStore.getState();
    if (store.tabsByChat[chat]?.some((tab) => tab.id === id)) {
      store.selectTab(chat, id);
      revealLocalShell(scope);
    }
  };
  return { tabs, activeId, select, surface, showShells, showHerdr };
}
