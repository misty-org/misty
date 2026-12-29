import { create } from "zustand";
import { persist } from "zustand/middleware";

const defaultAppRoute = "/build";
const workspaceRoutes = [
  "/agents",
  "/spaces",
  "/build",
  "/work",
  "/tasks",
  "/bots",
  "/browser",
  "/files",
  "/calendar",
  "/automations",
  "/skills",
  "/hub",
  "/chats",
  "/library",
  "/mobile",
];

interface AppRouteMemoryStore {
  lastAppRoute: string;
  rememberAppRoute: (path: string) => void;
  resetAppRoute: () => void;
}

export const useAppRouteMemoryStore = create<AppRouteMemoryStore>()(
  persist(
    (set, get) => ({
      lastAppRoute: defaultAppRoute,
      rememberAppRoute: (path) => {
        const normalized = normalizeRememberedRoute(path);
        if (normalized && get().lastAppRoute !== normalized) set({ lastAppRoute: normalized });
      },
      resetAppRoute: () => set({ lastAppRoute: defaultAppRoute }),
    }),
    {
      name: "misty:app-route-memory",
      partialize: (state) => ({ lastAppRoute: state.lastAppRoute }),
      merge: (persistedState, currentState) => {
        const persisted = persistedState as Partial<AppRouteMemoryStore> | undefined;
        return {
          ...currentState,
          lastAppRoute: normalizeRememberedRoute(persisted?.lastAppRoute ?? "") ?? defaultAppRoute,
        };
      },
    },
  ),
);

export function isRememberableAppRoute(path: string): boolean {
  return normalizeRememberedRoute(path) !== null;
}

function normalizeRememberedRoute(path: string): string | null {
  if (typeof path !== "string") return null;
  const pathname = path.split(/[?#]/, 1)[0];
  if (
    ["/home", "/new", "/editor", "/apps/browser"].includes(pathname) ||
    pathname.startsWith("/home/")
  )
    return defaultAppRoute;
  if (pathname === "/apps/agents") return path.replace("/apps/agents", "/agents");
  if (!workspaceRoutes.some((route) => pathname === route || pathname.startsWith(`${route}/`)))
    return null;
  return path.split("#", 1)[0];
}
