import { lazyPart } from "@/shared/lib/LazyPart";
import { resolveStartupRoute, routes, useAppRouteMemoryStore } from "@/shell";
import { RegisterPage, SignInPage, useAuth } from "@/features/account";
import { useSetupStore } from "@/features/account";
import { WelcomePage } from "@/features/onboarding";
import { SpaceInvitationRedemption } from "@/features/spaces";
import { createBrowserRouter, Navigate } from "react-router-dom";
import { AppFrameLayout } from "@/desktop/shell/AppFrameLayout";
import { AppPagesLayout } from "@/desktop/shell/AppPagesLayout";
import { RootLayout } from "@/desktop/shell/RootLayout";
import { isDeepLinkRouteAllowed, resolveAuthDeepLinkRoute } from "./navigation";

const SetupPage = lazyPart(() =>
  import("@/features/onboarding/setup-page/SetupPage").then((module) => module.SetupPage),
);

const ServerSetupPage = lazyPart(() =>
  import("@/features/server-setup/ServerSetupPage").then((module) => module.ServerSetupPage),
);

const UpdatePage = lazyPart(() =>
  import("@/features/updater/UpdatePage").then((module) => module.UpdatePage),
);
function StartupRedirect() {
  const { user } = useAuth();
  const welcomed = useSetupStore((state) => state.welcomed);
  const lastAppRoute = useAppRouteMemoryStore((state) => state.lastAppRoute);
  if (!user) return <Navigate to={welcomed ? routes.signIn : routes.welcome} replace />;
  return <Navigate to={resolveStartupRoute(lastAppRoute)} replace />;
}
export const router = createBrowserRouter([
  {
    path: routes.root,
    element: (
      <RootLayout
        isDeepLinkRouteAllowed={isDeepLinkRouteAllowed}
        resolveAuthDeepLinkRoute={resolveAuthDeepLinkRoute}
      />
    ),
    children: [
      {
        element: <AppFrameLayout />,
        children: [
          {
            index: true,
            element: <StartupRedirect />,
          },
          {
            element: <AppPagesLayout />,
            children: [
              {
                path: "new",
                element: null,
              },
              {
                path: "agents",
                element: null,
              },
              { path: "build/*", element: null },
              { path: "work/*", element: null },
              { path: "editor/*", element: null },
              { path: "terminal/*", element: null },
              { path: "tasks/*", element: null },
              { path: "bots/*", element: null },
              { path: "calendar/*", element: null },
              { path: "memory/*", element: null },
              { path: "hub/*", element: null },
              { path: "activity/*", element: null },
              { path: "automations/*", element: null },
              { path: "plugins/*", element: null },
              { path: "skills/*", element: null },
              { path: "mobile/*", element: null },
              { path: "chats/*", element: null },
              { path: "library/*", element: null },
              { path: "files/*", element: null },
              { path: "draft/:draftId?", element: null },
              { path: "spaces/*", element: null },
              {
                path: "browser/*",
                element: null,
              },
              {
                path: "welcome",
                element: <WelcomePage />,
              },
              {
                path: "setup",
                element: <SetupPage />,
              },
              {
                path: "signin",
                element: <SignInPage />,
              },
              {
                path: "register",
                element: <RegisterPage />,
              },
              {
                path: "server-setup",
                element: <ServerSetupPage />,
              },
              {
                path: "update",
                element: <UpdatePage />,
              },
              {
                path: "invite/:token",
                element: <SpaceInvitationRedemption />,
              },
              ...(import.meta.env.DEV
                ? [
                    {
                      path: "dev/ui",
                      lazy: async () => ({
                        Component: (await import("@/dev/UiGallery")).default,
                      }),
                    },
                  ]
                : []),
            ],
          },
          {
            path: "settings",
            element: null,
          },
          {
            path: "*",
            element: <StartupRedirect />,
          },
        ],
      },
    ],
  },
]);
