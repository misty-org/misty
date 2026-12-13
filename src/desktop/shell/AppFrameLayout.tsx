import { nativeWorkspaceRecoveryEnabled } from "@/features/app-windows";
import { useWorkspaceRecoveryState } from "@/features/app-windows";
import { useWorkspaceRecoveryRetry } from "@/features/app-windows";
import { SpacesRealtimeBridge } from "@/features/spaces/SpacesRealtimeBridge";
import {
  AgentControlQuestions,
  ChannelThreadsBridge,
  defaultChoices,
  useEnginesList,
} from "@/features/agents";
import { SignedOutUpdateCheck, UpdateNotices } from "@/features/updater/UpdateNotices";
import { lazy, Suspense, useEffect, useState } from "react";
import { Navigate, useLocation } from "react-router-dom";
import { useAuth } from "@/features/account";
import { isAuthPath, isSignedOutPath, routes } from "@/shell";
import { useSetupStore } from "@/features/account";
import { desktopRouteIdFromPath } from "@/routing/navigation";
import { UnsavedQuitGuard } from "@/features/app-windows";
import { NewSpaceRequests, SpaceWindowBridge } from "@/features/spaces";
import { accountScopeFor } from "@/features/app-windows";

const desktopLayoutPromise = import("@/desktop/shell/DesktopLayout").then((layout) => ({
  default: layout.DesktopLayout,
}));
const DesktopLayout = lazy(() => desktopLayoutPromise);

export function AppFrameLayout() {
  const { user, transitioning } = useAuth();
  const [layoutReady, setLayoutReady] = useState(false);
  useEffect(() => {
    let active = true;
    void desktopLayoutPromise.then(
      () => active && setLayoutReady(true),
      () => active && setLayoutReady(true),
    );
    return () => {
      active = false;
    };
  }, []);
  const recovery = useWorkspaceRecoveryState();
  const location = useLocation();
  const isAuthRoute = isAuthPath(location.pathname);
  const welcomed = useSetupStore((state) => state.welcomed);
  const accountScope = accountScopeFor(user?.id);
  useWorkspaceRecoveryRetry(user && !isAuthRoute && !transitioning ? accountScope : "");

  const here = `${location.pathname}${location.search}${location.hash}`;
  const returnTo = isAuthRoute || location.pathname === routes.root ? undefined : here;
  const signInFirst = !user && !transitioning && !isSignedOutPath(location.pathname);
  const engines = useEnginesList();
  const noEngine = Boolean(engines.data) && defaultChoices(engines.data ?? []).length === 0;
  const onSetup = location.pathname === routes.setup;
  const engineFirst =
    Boolean(user) && !transitioning && welcomed && noEngine && !isAuthRoute && !onSetup;
  const setUpFirst = (Boolean(user) && !transitioning && !welcomed && !isAuthRoute) || engineFirst;
  const readyLabel =
    transitioning && !isAuthRoute
      ? "Restoring account"
      : signInFirst || setUpFirst
        ? null
        : !isAuthRoute &&
            nativeWorkspaceRecoveryEnabled() &&
            (recovery.accountId !== accountScope || (!recovery.ready && !recovery.usable))
          ? "Restoring workspace"
          : !layoutReady
            ? "Opening Misty"
            : null;
  const loadingLabel = readyLabel;

  if (signInFirst)
    return (
      <Navigate
        to={welcomed ? routes.signIn : routes.welcome}
        replace
        state={returnTo ? { from: returnTo } : null}
      />
    );
  if (setUpFirst)
    return <Navigate to={routes.setup} replace state={returnTo ? { from: returnTo } : null} />;
  if (loadingLabel) return null;

  if (isAuthRoute) {
    return (
      <>
        <Suspense fallback={null}>
          <DesktopLayout getRouteId={desktopRouteIdFromPath} />
        </Suspense>
        <SignedOutUpdateCheck />
      </>
    );
  }

  return (
    <>
      <Suspense key={`account:${user?.id ?? "anonymous"}`} fallback={null}>
        <DesktopLayout getRouteId={desktopRouteIdFromPath} />
      </Suspense>
      <SpacesRealtimeBridge />
      <ChannelThreadsBridge />
      <SpaceWindowBridge />
      <NewSpaceRequests />
      <AgentControlQuestions />
      <UpdateNotices accountScope={accountScope} />
      <UnsavedQuitGuard />
    </>
  );
}
