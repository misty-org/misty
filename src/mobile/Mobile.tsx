import "@/setup/feature_seams_shared";
import "@/setup/feature_seams_mobile";
import "@/styles/styles.css";
import "@/styles/app.css";
import ReactDOM from "react-dom/client";
import { MemoryRouter } from "react-router-dom";
import {
  FormFactorProvider,
  NoticeViewport,
  TooltipProvider,
  PaneLoading,
  StackNavigator,
  Surface,
  TabBar,
  TabBarItem,
  appIcons,
  spaceIcons,
  type StackRoute,
} from "@misty/ui";
import { loadServerChoice } from "@/api/deployment/server_choice";
import {
  AccountClosingNotice,
  AccountSuspendedNotice,
  AuthProvider,
  DeviceApprovalDialog,
  SecurityNotices,
  ServerAlertsNotice,
  deliverGoogleSignInCode,
  deviceCodeFromLink,
  openDeviceApproval,
  useAuth,
} from "@/features/account";
import { MobilePresenceRoot } from "@/features/presence";
import {
  NewSpaceRequests,
  SpaceInvitationRedemption,
  SpaceSectionView,
  agentChannelPagePort,
  hideChatMembers,
  useSpacesStore,
} from "@/features/spaces";
import { SpacesRealtimeConnection } from "@/features/spaces/SpacesRealtimeConnection";
import { applyCachedAppTheme, installMobilePushSync, openSettingsEvent } from "@/features/settings";
import { installUiStorage } from "@/shared/lib/ui_storage";
import { installExternalLinkRouting } from "@/shared/platform/open_external_link";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
import { AppErrorBoundary } from "@/setup/AppErrorBoundary";
import { AppNoticePublisher } from "@/setup/AppNoticePublisher";
import { useEffect, useRef, useState } from "react";
import { openRouteEvent } from "@/shared/lib/open_route";
import { openProjectsEvent } from "@/shared/lib/open_projects";
import { shellNavigationPort } from "@/shell/shell_navigation_port";
import {
  mobileLinkPlace,
  openMobilePlace,
  placeKey,
  placePath,
  routeToMobilePlace,
  useMobileNavigation,
  type MobilePlace,
  type MobileTab,
} from "@/mobile/shell/mobile_navigation";
import { useMobileSpaceAgents } from "@/mobile/shell/space_agents";
import { MobileAuthFlow } from "@/mobile/screens/account/MobileAuthFlow";
import { MobileSignInSheet } from "@/mobile/screens/account/MobileSignInSheet";
import { AgentChannelScreen } from "@/mobile/screens/agents/AgentChannelScreen";
import { useMobileAgentThreadsStore } from "@/mobile/screens/agents/mobile_agent_threads";
import { ChannelScreen } from "@/mobile/screens/chat/ChannelScreen";
import { ComputersScreen } from "@/mobile/screens/computers/ComputersScreen";
import { PersonScreen } from "@/mobile/screens/people/PersonScreen";
import { SearchScreen } from "@/mobile/screens/search/SearchScreen";
import { SpaceScreen } from "@/mobile/screens/spaces/SpaceScreen";
import { SpaceSettingsScreen } from "@/mobile/screens/spaces/SpaceSettingsScreen";
import { SpacesScreen } from "@/mobile/screens/spaces/SpacesScreen";
import { YouScreen } from "@/mobile/screens/you/YouScreen";

agentChannelPagePort.provide(({ channel, threadId }) => (
  <AgentChannelScreen conversation={channel} threadId={threadId} />
));

const EMPTY_MOBILE_ATTENTION = { bySpace: new Map() };

shellNavigationPort.provide({
  switchSpace: (spaceId) => useMobileNavigation.getState().setActiveSpace(spaceId),
  openRoute: (route) => {
    const place = routeToMobilePlace(route);
    if (place) openMobilePlace(place, true);
  },
  useFocusedRoute: () => "",
  useAttentionCounts: () => EMPTY_MOBILE_ATTENTION,
  useActiveSpace: () => {
    const activeSpaceId = useMobileNavigation((state) => state.activeSpaceId);
    return useSpacesStore(
      (state) => state.spaces.find((item) => item.id === activeSpaceId) ?? state.spaces[0],
    );
  },
});

function routeFor(place: MobilePlace): StackRoute {
  const key = placeKey(place);
  if (place.kind === "space") return { key, render: () => <SpaceScreen spaceId={place.spaceId} /> };
  if (place.kind === "section")
    return {
      key,
      render: () => (
        <SpaceSectionView spaceId={place.spaceId} section={place.section} itemId={place.itemId} />
      ),
    };
  if (place.kind === "space-settings")
    return {
      key,
      render: () => <SpaceSettingsScreen spaceId={place.spaceId} />,
    };
  if (place.kind === "space-members")
    return {
      key,
      render: () => <SpaceSettingsScreen spaceId={place.spaceId} initialSection="people" />,
    };
  if (place.kind === "invite") return { key, render: () => <SpaceInvitationRedemption /> };
  if (place.kind === "channel")
    return {
      key,
      render: () => (
        <ChannelScreen
          spaceId={place.spaceId}
          conversationId={place.conversationId}
          messageId={place.messageId}
          threadId={place.threadId}
        />
      ),
    };
  if (place.kind === "person")
    return { key, render: () => <PersonScreen spaceId={place.spaceId} userId={place.userId} /> };
  return { key, title: "Spaces", render: () => <SpacesScreen /> };
}

const searchRoutes: StackRoute[] = [{ key: "search", render: () => <SearchScreen /> }];
const computersRoutes: StackRoute[] = [{ key: "computers", render: () => <ComputersScreen /> }];
const youRoutes: StackRoute[] = [{ key: "you", render: () => <YouScreen /> }];
const tabs = new Set<string>(["spaces", "search", "computers", "you"]);

function MobileTabs() {
  const tab = useMobileNavigation((state) => state.tab);
  const [routes, setRoutes] = useState<readonly StackRoute[]>(() =>
    placePath(useMobileNavigation.getState().opening?.place ?? { kind: "spaces" }).map(routeFor),
  );
  useEffect(
    () =>
      useMobileNavigation.subscribe((state, previous) => {
        const opening = state.opening;
        if (!opening || opening === previous.opening) return;
        if (opening.place.kind === "channel") hideChatMembers();
        const route = routeFor(opening.place);
        setRoutes((current) =>
          opening.push
            ? [...current.filter((one) => one.key !== route.key), route]
            : placePath(opening.place).map(routeFor),
        );
      }),
    [],
  );
  return (
    <TabBar
      label="Places"
      value={tab}
      onValueChange={(value) => {
        if (tabs.has(value)) useMobileNavigation.getState().setTab(value as MobileTab);
      }}
    >
      <TabBarItem value="spaces" label="Spaces" icon={spaceIcons.space}>
        <StackNavigator label="Spaces" routes={routes} onChange={setRoutes} />
      </TabBarItem>
      <TabBarItem value="search" label="Search" icon={appIcons.search}>
        <StackNavigator label="Search" initialRoutes={searchRoutes} />
      </TabBarItem>
      <TabBarItem value="computers" label="Devices" icon={appIcons.computers}>
        <StackNavigator label="Devices" initialRoutes={computersRoutes} />
      </TabBarItem>
      <TabBarItem value="you" label="You" icon={appIcons.you}>
        <StackNavigator label="You" initialRoutes={youRoutes} />
      </TabBarItem>
    </TabBar>
  );
}

function MobileLayout() {
  const { user, transitioning } = useAuth();
  const loadSpaces = useSpacesStore((state) => state.load);
  const signedIn = useRef("");
  useEffect(() => {
    if (!user) return;
    void loadSpaces().catch(() => undefined);
    return installMobilePushSync();
  }, [user, loadSpaces]);
  useEffect(() => {
    const id = user?.id ?? "";
    if (signedIn.current && signedIn.current !== id) {
      useMobileNavigation.getState().reset();
      useMobileSpaceAgents.getState().reset();
      useMobileAgentThreadsStore.getState().reset();
    }
    signedIn.current = id;
  }, [user?.id]);
  useEffect(() => {
    const onOpenRoute = (event: Event) => {
      const detail = (event as CustomEvent<{ route?: string }>).detail;
      if (!detail?.route) return;
      const place = routeToMobilePlace(detail.route);
      if (place) openMobilePlace(place, true);
    };
    const onOpenProjects = () => {
      const activeSpaceId =
        useMobileNavigation.getState().activeSpaceId || useSpacesStore.getState().spaces[0]?.id;
      if (activeSpaceId)
        openMobilePlace({ kind: "section", spaceId: activeSpaceId, section: "tasks" }, true);
    };
    const onOpenSettings = () => {
      useMobileNavigation.getState().setTab("you");
    };
    window.addEventListener(openRouteEvent, onOpenRoute);
    window.addEventListener(openProjectsEvent, onOpenProjects);
    window.addEventListener(openSettingsEvent, onOpenSettings);
    return () => {
      window.removeEventListener(openRouteEvent, onOpenRoute);
      window.removeEventListener(openProjectsEvent, onOpenProjects);
      window.removeEventListener(openSettingsEvent, onOpenSettings);
    };
  }, []);
  return (
    <Surface tone="page" className="h-dvh w-full overflow-hidden">
      <MobilePresenceRoot accountId={user?.id} />
      <AccountSuspendedNotice />
      <AccountClosingNotice />
      <ServerAlertsNotice />
      <SecurityNotices />
      <DeviceApprovalDialog />
      <MobileSignInSheet />
      {transitioning ? (
        <PaneLoading label="Signing in" />
      ) : user ? (
        <MobileTabs key={user.id} />
      ) : (
        <MobileAuthFlow />
      )}
    </Surface>
  );
}

function handleMobileDeepLinks(urls: string[] | null | undefined) {
  if (!urls?.length) return;
  for (const raw of urls) {
    try {
      const url = new URL(raw);
      if (url.protocol !== "misty:") continue;
      const path = [url.hostname, ...url.pathname.split("/").filter(Boolean)].join("/");
      if (path === "auth/google/complete") {
        deliverGoogleSignInCode(url.searchParams.get("code") ?? "");
        continue;
      }
      if (path === "device") {
        const code = deviceCodeFromLink(url);
        if (code !== null) openDeviceApproval(code);
        continue;
      }
      const place = mobileLinkPlace(path);
      if (place) openMobilePlace(place);
    } catch {}
  }
}

if (hasTauriInternals()) {
  void getCurrent()
    .then(handleMobileDeepLinks)
    .catch(() => undefined);
  void onOpenUrl(handleMobileDeepLinks).catch(() => undefined);
}

installExternalLinkRouting();
applyCachedAppTheme();
installUiStorage();

const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);

export const mobileStartup = (async () => {
  await Promise.race([
    loadServerChoice().catch(() => undefined),
    new Promise((resolve) => setTimeout(resolve, 600)),
  ]);
  root.render(
    <AppErrorBoundary>
      <FormFactorProvider value="touch" platform={window.__mistyPlatform}>
        <TooltipProvider shortcutHints={false}>
          <MemoryRouter>
            <AuthProvider>
              <SpacesRealtimeConnection />
              <NewSpaceRequests />
              <AppNoticePublisher />
              <MobileLayout />
            </AuthProvider>
          </MemoryRouter>
          <NoticeViewport />
        </TooltipProvider>
      </FormFactorProvider>
    </AppErrorBoundary>,
  );
})();
