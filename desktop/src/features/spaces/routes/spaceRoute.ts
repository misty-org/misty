import { useLocation } from "react-router-dom";

const validSections = new Set([
  "home",
  "social",
  "chat",
  "tasks",
  "artifacts",
  "voice",
  "page",
  "docs",
  "slides",
  "sheets",
  "whiteboard",
  "file",
  "members",
  "settings",
]);
// A page by its old name, in links people kept.
const movedSections: Record<string, string> = { canvas: "page" };
const itemSections = new Set(["voice", "page", "docs", "slides", "sheets", "whiteboard", "file"]);
interface SpaceRoute {
  activeSpaceId: string;
  section: string;
  itemId: string;
}

export function useSpaceRoute(): SpaceRoute {
  const location = useLocation();
  const routeParts = location.pathname.split("/").filter(Boolean);
  const defaultSection = "tasks";
  const asked = routeParts[2] ?? defaultSection;
  const routeSection = movedSections[asked] ?? asked;
  return {
    activeSpaceId: routeParts[0] === "spaces" ? decodeRouteSegment(routeParts[1] ?? "") : "",
    section: validSections.has(routeSection) ? routeSection : defaultSection,
    itemId: itemSections.has(routeSection) ? decodeRouteSegment(routeParts[3] ?? "") : "",
  };
}

function decodeRouteSegment(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return "";
  }
}

/**
 * Extracts an artifact ID from a workspace tab route (e.g. `/spaces/:s/docs/:id`, `/sheets/:id`, `/slides/:id`, `/canvas/:id`, `/whiteboard/:id`).
 */
export function artifactIdFromRoute(route: string | undefined): string | null {
  if (!route) return null;
  const match = /\/spaces\/[^/]+\/(?:docs|sheets|slides|canvas|whiteboard)\/([^/?#]+)/.exec(route);
  return match?.[1] ? decodeURIComponent(match[1]) : null;
}
