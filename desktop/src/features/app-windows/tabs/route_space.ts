import { switchSpaceWindow, spaceWindow } from "./space_window";

/** The Space a route is in, when it names one. */
export function spaceOfRoute(route: string): string | null {
  const [path = "", query = ""] = route.split("#")[0]!.split("?");
  const named = /^\/spaces\/([^/]+)(?:\/|$)/.exec(path)?.[1];
  if (!named) return new URLSearchParams(query).get("space") || null;
  try {
    return decodeURIComponent(named);
  } catch {
    return null;
  }
}

/** A window shows one Space, so it goes to the Space of what is about to open. */
export function enterSpaceOfRoute(route: string, joined: (spaceId: string) => boolean): boolean {
  const target = spaceOfRoute(route);
  if (!target || target === spaceWindow().spaceId || !joined(target)) return false;
  switchSpaceWindow(target);
  return true;
}
