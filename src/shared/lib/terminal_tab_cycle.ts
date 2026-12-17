// Orca src/renderer/src/lib/workspace/tabs/tab-type-cycle.ts.
// MIT, Copyright (c) 2026 Lovecast Inc.
export interface CycleTab {
  type: "terminal" | "agent-session" | "other";
  id: string;
  tabId: string;
}

/** Preserve exact split-tab identity even when two views share an entity. */
export function getNextTerminalCycleTab(
  tabs: readonly CycleTab[],
  active: CycleTab,
  direction: -1 | 1,
): CycleTab | undefined {
  const eligibleTabs = tabs.filter(
    (tab) => tab.type === "terminal" || tab.type === "agent-session",
  );
  const exactIndex = eligibleTabs.findIndex((tab) => tab.tabId === active.tabId);
  const currentIndex =
    exactIndex !== -1
      ? exactIndex
      : eligibleTabs.findIndex((tab) => tab.type === active.type && tab.id === active.id);
  if (!eligibleTabs.length || (eligibleTabs.length === 1 && currentIndex === 0)) return;
  const startIndex = currentIndex === -1 ? (direction > 0 ? -1 : 0) : currentIndex;
  return eligibleTabs[(startIndex + direction + eligibleTabs.length) % eligibleTabs.length];
}
