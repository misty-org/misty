import { routes } from "@/shell";
import { useNativeSessionStore } from "@/features/account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { Surface, Text } from "@misty/ui";
import { useEffect } from "react";
import { Outlet, useLocation } from "react-router-dom";

const appPageTitles = new Map<string, string>([
  [routes.work, "Misty - Work"],
  [routes.editor, "Misty - Editor"],
  [routes.tasks, "Misty - Tasks"],
  [routes.hub, "Misty - Hub"],
  [routes.chats, "Misty - Chats"],
  [routes.library, "Misty - Library"],
  [routes.files, "Misty - Files"],
  [routes.spaces, "Misty - Spaces"],
  [routes.agents, "Misty - Agents"],
  [routes.signIn, "Misty - Sign in"],
  [routes.register, "Misty - Register"],
  [routes.welcome, "Misty"],
  [routes.setup, "Misty - Setup"],
  [routes.update, "Misty - Update"],
]);

export function AppPagesLayout() {
  const location = useLocation();
  const refreshSession = useNativeSessionStore((state) => state.refreshSession);

  useEffect(() => {
    const match = [...appPageTitles.keys()]
      .sort((left, right) => right.length - left.length)
      .find((path) => location.pathname === path || location.pathname.startsWith(`${path}/`));
    document.title = match ? (appPageTitles.get(match) ?? "Misty") : "Misty";
    window.getSelection()?.removeAllRanges();
  }, [location.pathname]);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    const interval = window.setInterval(
      () => {
        void refreshSession();
      },
      10 * 60 * 1000,
    );
    return () => window.clearInterval(interval);
  }, [refreshSession]);

  return (
    <Text bare as="div" tone="default" className="app-pages-root h-full min-h-0">
      <Surface as="main" tone="page" className="h-full min-h-0">
        <Outlet />
      </Surface>
    </Text>
  );
}
