import { useMemo } from "react";
import { useLocation } from "react-router-dom";

export function spaceAgentsPath(spaceId: string) {
  return `/spaces/${encodeURIComponent(spaceId)}/agents`;
}

export function spaceHubPath(spaceId: string) {
  return `/spaces/${encodeURIComponent(spaceId)}/hub`;
}

const validSections = new Set([
  "home",
  "hub",
  "social",
  "chat",
  "tasks",
  "agents",
  "artifacts",
  "ai",
  "voice",
  "docs",
  "slides",
  "sheets",
  "canvas",
  "whiteboard",
  "members",
  "settings",
]);
const renamedSections: Record<string, string> = {
  explore: "home",
  core: "ai",
  orchestrator: "ai",
};
const validSettingsSections = new Set(["general", "members", "connections", "suggestions"]);

interface SpaceRoute {
  activeSpaceId: string;
  section: string;
  settingsSection: string;
  libraryCollection: string;
  conversationId: string | null;
  itemId: string;
}

export function useSpaceRoute(): SpaceRoute {
  const location = useLocation();
  const search = useMemo(() => new URLSearchParams(location.search), [location.search]);
  const routeParts = location.pathname.split("/").filter(Boolean);
  const defaultSection = "tasks";
  const requestedSection = routeParts[2] ?? defaultSection;
  const routeSection = renamedSections[requestedSection] ?? requestedSection;
  const requestedSettingsSection =
    routeParts[3] === "integrations" ? "connections" : (routeParts[3] ?? "");

  return {
    activeSpaceId: routeParts[0] === "spaces" ? decodeRouteSegment(routeParts[1] ?? "") : "",
    section: validSections.has(routeSection) ? routeSection : defaultSection,
    settingsSection: validSettingsSections.has(requestedSettingsSection)
      ? requestedSettingsSection
      : "general",
    libraryCollection: search.get("collection") ?? "recent",
    conversationId: search.get("conversation"),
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

export function renamedSectionPath(pathname: string): string | null {
  const parts = pathname.split("/");
  const renamed = parts[1] === "spaces" ? renamedSections[parts[3] ?? ""] : undefined;
  if (!renamed) return null;
  parts[3] = renamed;
  return parts.join("/");
}

function decodeRouteSegment(value: string): string {
  try {
    return decodeURIComponent(value);
  } catch {
    return "";
  }
}
