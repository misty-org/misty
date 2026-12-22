import { linkedThreadFromLink, linkedThreadPath } from "@/shared/lib/linked_thread_route";
import { libraryShareRoute } from "@/shared/lib/library_share_route";
import { agentDraftRoute } from "@/shared/lib/agent_draft_route";
import { openPromptLink } from "./prompt_deep_link";
import { deliverGoogleSignInCode } from "@/features/account";
import { deviceCodeFromLink, openDeviceApproval, openSetupDeepLink } from "@/features/account";
import { isLinkTargetWindow } from "@/features/app-windows";
import { isSettingsSection, openSettings } from "@/features/settings";
import {
  OAUTH_CALLBACK_EVENT,
  type OAuthCallbackEventDetail,
} from "@/features/plugins/oauth_broker_client";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrent, onOpenUrl } from "@tauri-apps/plugin-deep-link";
const mistyDeepLinkScheme = "misty:";
const ignoredMistyHosts = new Set(["recent", "starred", "trash"]);
export function installMistyDeepLinkHandler(
  navigate: (route: string) => void,
  isRouteAllowed: (route: string) => boolean,
  resolveAuthRoute: () => string,
): () => void {
  let active = true;
  let unlisten: UnlistenFn | null = null;
  let lastCurrentSignature: string | null = null;
  let lastHandledAt = 0;
  const currentUrlPoll: number | null = null;
  const handleUrls = async (urls: string[] | null, source: "current" | "event") => {
    if (!active || !urls) return;
    const mistyUrls = urls.filter((url) => !isWebUrl(url));
    if (!mistyUrls.length) return;
    if (!(await isLinkTargetWindow())) return;
    if (!active) return;
    const signature = mistyUrls.join("\n");
    if (source === "current" && signature === lastCurrentSignature) return;
    if (signature === lastCurrentSignature && Date.now() - lastHandledAt < 1500) return;
    lastCurrentSignature = signature;
    lastHandledAt = Date.now();
    for (const url of mistyUrls) {
      const route = routeForMistyDeepLink(url, isRouteAllowed, resolveAuthRoute);
      if (route) {
        navigate(route);
        return;
      }
    }
  };
  const handleCurrentUrls = async () => {
    try {
      if (!hasTauriInternals()) return;
      await handleUrls(await getCurrent(), "current");
    } catch {}
  };
  const handleVisibleCurrentUrls = () => {
    if (document.visibilityState === "visible") void handleCurrentUrls();
  };
  void (async () => {
    try {
      if (!hasTauriInternals()) return;
      await handleCurrentUrls();
      unlisten = await onOpenUrl((urls) => void handleUrls(urls, "event"));
    } catch {}
  })();
  window.addEventListener("focus", handleCurrentUrls);
  document.addEventListener("visibilitychange", handleVisibleCurrentUrls);
  return () => {
    active = false;
    window.removeEventListener("focus", handleCurrentUrls);
    document.removeEventListener("visibilitychange", handleVisibleCurrentUrls);
    if (currentUrlPoll !== null) window.clearInterval(currentUrlPoll);
    if (unlisten) void unlisten();
  };
}
export function routeForMistyDeepLink(
  rawUrl: string,
  isRouteAllowed: (route: string) => boolean,
  resolveAuthRoute: () => string,
): string | null {
  const url = parseMistyDeepLink(rawUrl);
  if (!url || url.username || url.password || url.port) return null;
  let parts: string[];
  try {
    parts = deepLinkParts(url);
  } catch {
    return null;
  }
  const [first, ...rest] = parts;
  if (!first || ignoredMistyHosts.has(first)) return null;
  if (first === "open" && rest[0] === "library") {
    const route = libraryShareRoute(rawUrl);
    return route && isRouteAllowed(route) ? route : null;
  }
  if (first === "linked") {
    const target = linkedThreadFromLink(rawUrl);
    if (!target) return null;
    const route = linkedThreadPath(target);
    return isRouteAllowed(route.split("?")[0]!) ? route : null;
  }
  if (
    (first === "new" && !rest.length) ||
    (first === "open" && rest.length === 1 && rest[0] === "new")
  ) {
    // A prompt is a review request. Never forward its query to the general router.
    if (url.search) openPromptLink(url);
    return null;
  }
  if (first === "draft" || (first === "open" && rest[0] === "draft")) {
    if (url.search || url.hash) return null;
    const route = "/" + (first === "open" ? rest : parts).join("/");
    return agentDraftRoute(route)?.id && isRouteAllowed(route) ? route : null;
  }
  if (first === "pair" || first === "device" || (first === "open" && rest[0] === "pair")) {
    if (rest.length !== (first === "open" ? 1 : 0)) return null;
    const code = deviceCodeFromLink(url);
    if (code !== null) openDeviceApproval(code);
    return null;
  }
  if (first === "open") {
    return normalizeDeepLinkRoute(rest, url.search, isRouteAllowed);
  }
  if (first === "auth" && rest[0] === "google" && rest[1] === "complete") {
    deliverGoogleSignInCode(url.searchParams.get("code") ?? "");
    return null;
  }
  if (first === "oauth" && rest.length === 1 && rest[0] === "callback") {
    if (!url.hash && (url.searchParams.has("code") || url.searchParams.has("error"))) {
      window.dispatchEvent(
        new CustomEvent<OAuthCallbackEventDetail>(OAUTH_CALLBACK_EVENT, {
          detail: {
            url: rawUrl,
            code: url.searchParams.get("code") ?? "",
            state: url.searchParams.get("state") ?? "",
            error: url.searchParams.get("error") ?? "",
          },
        }),
      );
    }
    return null;
  }
  if (first === "auth") {
    return resolveAuthRoute();
  }
  if (first === "setup") {
    openSetupDeepLink(rawUrl);
    return null;
  }
  // T3 renamed Storage to Maintenance. Old links only select the page.
  if (first === "settings" && rest.length === 1 && rest[0] === "storage") {
    if (!url.search && !url.hash) openSettings("maintenance", "Workspace storage");
    return null;
  }
  if (first === "settings" && rest.length === 1 && isSettingsSection(rest[0]!)) {
    if (!url.search && !url.hash) openSettings(rest[0]);
    return null;
  }
  if (first === "connect-agent") {
    // Never accept a grant, a code, or a target server through a link.
    if (!rest.length && !url.search && !url.hash) openSettings("sessions", "Connected agents");
    return null;
  }
  return normalizeDeepLinkRoute(parts, url.search, isRouteAllowed);
}
function isWebUrl(rawUrl: string): boolean {
  try {
    const { protocol } = new URL(rawUrl);
    return protocol === "http:" || protocol === "https:";
  } catch {
    return false;
  }
}
function parseMistyDeepLink(rawUrl: string): URL | null {
  try {
    const url = new URL(rawUrl);
    return url.protocol === mistyDeepLinkScheme ? url : null;
  } catch {
    return null;
  }
}
function deepLinkParts(url: URL): string[] {
  return [url.hostname, ...url.pathname.split("/")]
    .map((part) => decodeURIComponent(part).trim().toLowerCase())
    .filter(Boolean);
}
function normalizeDeepLinkRoute(
  parts: string[],
  search: string,
  isRouteAllowed: (route: string) => boolean,
): string | null {
  if (search && new URLSearchParams(search).has("share")) {
    return null;
  }
  const route = `/${parts.join("/")}`;
  if (!isRouteAllowed(route)) {
    return null;
  }
  return `${route}${search}`;
}
