export const openRouteEvent = "misty:open-route";

export interface OpenRouteDetail {
  route?: string;
  newTab?: boolean;
  background?: boolean;
}

export function requestOpenRoute(route: string, newTab = false, background = false): void {
  window.dispatchEvent(
    new CustomEvent<OpenRouteDetail>(openRouteEvent, { detail: { route, newTab, background } }),
  );
}
