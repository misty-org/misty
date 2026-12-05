export const openExploreEvent = "misty:open-agents-page";

export function requestOpenExplore(tab: string, app?: string, search?: string): void {
  window.dispatchEvent(
    new CustomEvent<{ tab: string; app?: string; search?: string }>(openExploreEvent, {
      detail: { tab, ...(app ? { app } : {}), ...(search ? { search } : {}) },
    }),
  );
}
