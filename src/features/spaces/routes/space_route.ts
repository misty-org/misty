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
  "docs",
  "slides",
  "sheets",
  "canvas",
  "whiteboard",
  "members",
  "settings",
]);
interface SpaceRoute {
  activeSpaceId: string;
  section: string;
  itemId: string;
}

export function useSpaceRoute(): SpaceRoute {
  const location = useLocation();
  const routeParts = location.pathname.split("/").filter(Boolean);
  const defaultSection = "tasks";
  const routeSection = routeParts[2] ?? defaultSection;
  return {
    activeSpaceId: routeParts[0] === "spaces" ? decodeRouteSegment(routeParts[1] ?? "") : "",
    section: validSections.has(routeSection) ? routeSection : defaultSection,
    itemId:
      routeSection === "voice" ||
      routeSection === "docs" ||
      routeSection === "slides" ||
      routeSection === "sheets" ||
      routeSection === "canvas" ||
      routeSection === "whiteboard"
        ? decodeRouteSegment(routeParts[3] ?? "")
        : "",
  };
}

function decodeRouteSegment(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return "";
  }
}
