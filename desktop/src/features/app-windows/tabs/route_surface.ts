import type { OpenWorkspaceSurfaceRequest, WorkspaceSurfaceId } from "./workspace_views";

export function isRetiredWebRoute(pathname: string): boolean {
  const path = pathname.split(/[?#]/)[0];
  return (
    ["/", "/new", "/home", "/discover"].includes(path) ||
    path.startsWith("/home/") ||
    path.startsWith("/browser/") ||
    (path.startsWith("/apps") && path !== "/apps/agents")
  );
}

export function workspaceSurfaceFromRoute(pathname: string): OpenWorkspaceSurfaceRequest | null {
  const path = pathname.split(/[?#]/)[0];
  if (
    path.startsWith("/settings") ||
    path.startsWith("/account") ||
    path === "/welcome" ||
    path === "/signin" ||
    path === "/register"
  )
    return null;
  const local = desktopPageFromRoute(path);
  if (local && !path.startsWith("/spaces/")) {
    return request("work", `app:${local}`, spaceToolTitles[local], pathname, local, "single");
  }
  if (path === "/chats" || path.startsWith("/chats/"))
    return request("chats", "tool:chats", "Chats", pathname, "chats", "single");
  if (path === "/scheduled")
    return request("agents", "tool:agents", "Agents", "/agents", "agents", "single");
  if (path === "/spaces" || path.startsWith("/spaces/")) {
    const parts = path.split("/").filter(Boolean);
    let spaceId = "";
    try {
      spaceId = decodeURIComponent(parts[1] ?? "");
    } catch {
      return null;
    }
    if (parts[2] === "voice") {
      let channelId = "";
      try {
        channelId = decodeURIComponent(parts[3] ?? "");
      } catch {
        return null;
      }
      if (!spaceId || !channelId) return null;
      return request(
        "space",
        `space:${spaceId}:voice:${channelId}`,
        "Voice channel",
        pathname,
        `${spaceId}:voice:${channelId}`,
      );
    }
    const tool = spaceToolFromSection(parts[2]);
    return request(
      "space",
      spaceId ? `space:${spaceId}:${tool}` : "tool:space",
      tool === "space" && !spaceId ? "Spaces" : spaceToolTitles[tool],
      pathname,
      spaceId ? `${spaceId}:${tool}` : "spaces",
      "single",
    );
  }
  if (path === "/agents" || path === "/apps/agents")
    return request(
      "agents",
      "tool:agents",
      "Agents",
      `/agents${new URL(pathname, "https://misty.local").search}`,
      "agents",
      "single",
    );
  return null;
}

export type DesktopPage = "workbench" | "skills" | "agent-tasks" | "memory" | "hub" | "mobile";
const TOP_LEVEL_DESKTOP_PAGES: Record<string, DesktopPage> = {
  "/work": "workbench",
  "/workbench": "workbench",
  // Retired pages. A saved tab or an old link lands on Work.
  "/terminal": "workbench",
  "/browser": "workbench",
  "/editor": "workbench",
  "/files": "workbench",
  "/tasks": "agent-tasks",
  "/agent-tasks": "agent-tasks",
  // The calendar is a view of Tasks.
  "/calendar": "agent-tasks",
  "/memory": "memory",
  "/hub": "hub",
  "/activity": "workbench",
  "/automations": "workbench",
  "/skills": "skills",
  "/mobile": "mobile",
};

export function desktopPageFromRoute(route: string): DesktopPage | null {
  const path = route.split(/[?#]/)[0]!.replace(/\/+$/, "") || "/";
  const topLevel = TOP_LEVEL_DESKTOP_PAGES[path];
  if (topLevel) return topLevel;
  const match =
    /^\/spaces\/[^/]+\/(terminal|workbench|activity|skills|agent-tasks|hub|mobile)$/.exec(path);
  if (!match) return null;
  const page = match[1]!;
  return page === "terminal" || page === "activity" ? "workbench" : (page as DesktopPage);
}

/** The Library and what opens in it: one page of Misty, whatever is open. `canvas` is a page by its
 *  old name, for the links people kept. */
export const librarySections: ReadonlySet<string> = new Set([
  "artifacts",
  "page",
  "docs",
  "slides",
  "sheets",
  "whiteboard",
  "file",
  "canvas",
]);

export const isLibraryPath = (path: string) => {
  const [root, space, section] = path.split("/").filter(Boolean);
  return root === "spaces" && !!space && librarySections.has(section ?? "");
};

type SpaceWorkspaceTool = "social" | "tasks" | "artifacts" | "agents" | "space" | DesktopPage;

const spaceToolTitles: Record<SpaceWorkspaceTool, string> = {
  workbench: "Work",
  skills: "Skills",
  "agent-tasks": "Tasks",
  memory: "Memory",
  mobile: "Mobile",
  hub: "Hub",
  agents: "Agents",
  tasks: "Tasks",
  artifacts: "Library",
  social: "Chat",
  space: "Space",
};

export function spaceWorkspaceToolFromRoute(pathname: string): SpaceWorkspaceTool {
  return spaceToolFromSection(pathname.split(/[?#]/)[0].split("/").filter(Boolean)[2]);
}

function request(
  surfaceId: WorkspaceSurfaceId,
  groupKey: OpenWorkspaceSurfaceRequest["groupKey"],
  title: string,
  route: string,
  instanceKey?: string,
  instancePolicy: OpenWorkspaceSurfaceRequest["instancePolicy"] = "multiple",
): OpenWorkspaceSurfaceRequest {
  return {
    surfaceId,
    groupKey,
    title,
    route,
    instanceKey,
    instancePolicy,
    syncExistingRoute: true,
  };
}

function spaceToolFromSection(section: string | undefined): SpaceWorkspaceTool {
  if (section === "terminal" || section === "activity") return "workbench";
  if (
    section === "skills" ||
    section === "agent-tasks" ||
    section === "workbench" ||
    section === "mobile" ||
    section === "hub"
  )
    return section;
  if (section === "chat" || section === "social") return "social";
  if (section === "agents") return "agents";
  if (section === "tasks") return "tasks";
  if (section && librarySections.has(section)) return "artifacts";
  return "space";
}
