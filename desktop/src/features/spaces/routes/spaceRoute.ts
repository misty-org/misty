import { useLocation } from "react-router-dom";
import { roomKinds } from "@features/spaces/rooms/roomKinds";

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
  const routeSection = routeParts[2] ?? defaultSection;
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

/** The file an editor's route is for, such as a Note at `/spaces/:space/page/:id`. */
export function artifactIdFromRoute(route = ""): string | null {
  const [, place, , kind = "", id = ""] = route.split(/[?#]/)[0]!.split("/");
  return place === "spaces" && Object.hasOwn(roomKinds, kind)
    ? decodeRouteSegment(id) || null
    : null;
}
