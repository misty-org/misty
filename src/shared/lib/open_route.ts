export const openRouteEvent = "misty:open-route";

export function requestOpenRoute(route: string, newTab = false): void {
  window.dispatchEvent(new CustomEvent(openRouteEvent, { detail: { route, newTab } }));
}
