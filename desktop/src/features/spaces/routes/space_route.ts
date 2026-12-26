import { useLocation } from "react-router-dom";

export function spaceAgentsPath(spaceId: string) {
  return `/spaces/${encodeURIComponent(spaceId)}/agents`;
}

const validSections = new Set([
  "home",
  "hub",
  "social",
  "chat",
  "tasks",
  "agents",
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
