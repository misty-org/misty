import { useEffect, useRef } from "react";
import {
  createMistyToolRouter,
  jsonResult,
  requireCatalogAction,
  textResult,
  VALID_DESKTOP_PAGES as CATALOG_VALID_DESKTOP_PAGES,
  WINDOW_ACTION_HANDLERS,
  WRITABLE_SETTING_ALLOWLIST,
  type AppControlHost,
  type DomainRouter,
  type MistyToolContext,
  type NativeDomainHandler,
  type WindowAction,
  type WindowActionHandler,
} from "@misty/runtime";
import { notify } from "@misty/ui";
import type { LocalToolHandler } from "@/features/agents";
import { invoke } from "@/native";
import {
  activeLayoutView,
  allLayoutViews,
  dockTreeViews,
  isEmptyTab,
  layoutTabs,
  tabLabel,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceDockNode,
} from "@/features/app-windows";
import { isSettingsSection, openSettings } from "@/features/settings";
import {
  applyAppTheme,
  appThemeSnapshot,
  cachedAppThemeMode,
  type AppThemeMode,
} from "@/features/settings/app_theme";
import { spaceChatConversationPath } from "@/features/spaces/chat/chat_route";
import { usePreviewTarget } from "@/features/work/preview_target";
import {
  resolveSetting,
  settingDefinitions,
  settingFits,
  useDevicePreferences,
  writeDevicePreference,
} from "@/features/settings/preference_access";
import { movedSettingsRoute } from "@/shared/lib/hub_route";
import { openRouteEvent } from "@/shared/lib/open_route";
import { errorText } from "@/shared/lib/format";
import { agentOfRun } from "@/features/spaces/rooms/run_agent";
import {
  offerSpaceTools,
  serveSpaceTools,
  withdrawSpaceTools,
} from "@/features/spaces/rooms/space_tool_server";
import { isLocalOrigin, livePreviews, previewAt } from "./live_previews";
import { checkDomainOwner } from "./misty_domain_owner";
import { roomPath } from "./room_kinds";
import { statusControl } from "./status_control";

export const ALLOWED_SETTING_KEYS: ReadonlySet<string> = WRITABLE_SETTING_ALLOWLIST;
/** What each of them takes, in the words the agent was given. */
const SETTING_VALUES = String(
  (
    requireCatalogAction("app", "settings_update").input_schema.properties as Record<
      string,
      { description?: string }
    >
  ).value?.description ?? "",
);
export const VALID_DESKTOP_PAGES: ReadonlySet<string> = CATALOG_VALID_DESKTOP_PAGES;

const REMOVED_DESKTOP_PAGES: ReadonlySet<string> = new Set([
  "plugins",
  "activity",
  "shell",
  "editor",
  "chats",
  "memory",
]);

interface PaneTreeSummary {
  type: "leaf" | "split";
  id: string;
  direction?: "horizontal" | "vertical";
  ratio?: number;
  activeViewId?: string | null;
  viewIds?: string[];
  first?: PaneTreeSummary;
  second?: PaneTreeSummary;
}

function summarizeDockNode(
  node: WorkspaceDockNode,
  paneIds: string[],
  splitIds: string[],
): PaneTreeSummary {
  if (node.type === "leaf") {
    paneIds.push(node.id);
    return {
      type: "leaf",
      id: node.id,
      activeViewId: node.activeViewId,
      viewIds: node.views.map((v) => v.id),
    };
  }
  splitIds.push(node.id);
  return {
    type: "split",
    id: node.id,
    direction: node.direction,
    ratio: node.ratio,
    first: summarizeDockNode(node.first, paneIds, splitIds),
    second: summarizeDockNode(node.second, paneIds, splitIds),
  };
}

function isAllowedDesktopRoute(route: string): boolean {
  const cleanPath = (route.split(/[?#]/)[0] ?? route).replace(/\/+$/, "") || "/";
  const segments = cleanPath.split("/").filter(Boolean);
  const first = segments[0]?.toLowerCase() ?? "";
  if (!first || REMOVED_DESKTOP_PAGES.has(first)) return false;
  if (VALID_DESKTOP_PAGES.has(first)) return true;
  if (first === "spaces" && segments.length >= 2) {
    const sub = segments[2]?.toLowerCase() ?? "";
    return !sub || !REMOVED_DESKTOP_PAGES.has(sub);
  }
  return Boolean(workspaceSurfaceFromRoute(route));
}

function routesMatch(existingRoute: string, targetRoute: string): boolean {
  if (existingRoute === targetRoute) return true;
  const cleanExisting = (existingRoute.split(/[?#]/)[0] ?? existingRoute).replace(/\/+$/, "");
  const cleanTarget = (targetRoute.split(/[?#]/)[0] ?? targetRoute).replace(/\/+$/, "");
  return Boolean(cleanExisting && cleanExisting === cleanTarget && !targetRoute.includes("?"));
}

function normalizeBuildRoute(route: string): string {
  if (route === "/work" || route === "/work/") return "/build";
  if (route.startsWith("/work?")) return `/build${route.slice("/work".length)}`;
  if (route.startsWith("/work#")) return `/build${route.slice("/work".length)}`;
  if (route.startsWith("/work/")) return `/build${route.slice("/work".length)}`;
  return route;
}

export function createAppControlHost(): AppControlHost {
  const openRoute = (asked: string, newTab = true) => {
    const route = normalizeBuildRoute(movedSettingsRoute(asked) ?? asked);
    if (!route.startsWith("/")) {
      throw new Error(
        `Cannot open "${route}" with app.navigate: only in-app Misty routes starting with "/" are supported. Open other web addresses with browser_open.`,
      );
    }
    const cleanPath = (route.split(/[?#]/)[0] ?? route).replace(/\/+$/, "") || "/";
    const firstSegment = cleanPath.split("/").filter(Boolean)[0]?.toLowerCase() ?? "";
    if (REMOVED_DESKTOP_PAGES.has(firstSegment)) {
      throw new Error(
        `Cannot open "${route}": "${firstSegment}" is not a valid Misty desktop page. Valid pages: ${[...VALID_DESKTOP_PAGES].join(", ")}.`,
      );
    }
    if (cleanPath === "/settings" || cleanPath.startsWith("/settings/")) {
      const rawSection = cleanPath.slice("/settings/".length).split("/")[0] ?? "";
      const section = rawSection && isSettingsSection(rawSection) ? rawSection : undefined;
      openSettings(section);
      return { opened: route, newTab: false, modal: "settings", section: section ?? null };
    }
    if (!isAllowedDesktopRoute(route)) {
      throw new Error(
        `Cannot open "${route}": not a valid Misty desktop page. Use one of: ${[...VALID_DESKTOP_PAGES].join(", ")}, or a valid /spaces/:id route.`,
      );
    }

    const store = useWorkspaceStore.getState();
    const existingViews = allLayoutViews(store.layout);
    const alreadyOpen = existingViews.find((view) => routesMatch(view.route, route));
    if (alreadyOpen) {
      const ownerTab = layoutTabs(store.layout).find((tab) =>
        dockTreeViews(tab.root).some((view) => view.id === alreadyOpen.id),
      );
      if (ownerTab) {
        store.selectTab(ownerTab.id);
      }
      store.focusView(alreadyOpen.id);
      window.dispatchEvent(
        new CustomEvent(openRouteEvent, { detail: { route: alreadyOpen.route, newTab: false } }),
      );
      return {
        opened: alreadyOpen.route,
        focused: true,
        newTab: false,
        background: false,
        tabId: ownerTab?.id ?? null,
        viewId: alreadyOpen.id,
        title: alreadyOpen.title,
      };
    }

    const beforeIds = new Set(existingViews.map((v) => v.id));
    const background = newTab;
    window.dispatchEvent(
      new CustomEvent(openRouteEvent, { detail: { route, newTab, background } }),
    );
    const layout = useWorkspaceStore.getState().layout;
    const views = allLayoutViews(layout);
    const created = views.find((v) => !beforeIds.has(v.id) && routesMatch(v.route, route));
    const matched = created ?? views.find((v) => routesMatch(v.route, route));
    if (!matched) {
      throw new Error(`Failed to open "${route}" in the Misty workspace.`);
    }
    const ownerTab = layoutTabs(layout).find((t) =>
      dockTreeViews(t.root).some((v) => v.id === matched.id),
    );
    return {
      opened: route,
      focused: false,
      newTab,
      background,
      tabId: ownerTab?.id ?? null,
      viewId: matched.id,
      title: matched.title,
    };
  };

  return {
    openArtifact: (spaceId, artifactId, kind = "docs") =>
      openRoute(roomPath(spaceId, kind, artifactId)),
    openChannel: (spaceId, channelId) => openRoute(spaceChatConversationPath(spaceId, channelId)),
    openTeam: (spaceId, teamId) =>
      openRoute(`/spaces/${encodeURIComponent(spaceId)}/tasks?team=${encodeURIComponent(teamId)}`),
    navigate: (route, newTab = true) => openRoute(route, newTab),
    listTabs: () => {
      const layout = useWorkspaceStore.getState().layout;
      return layoutTabs(layout)
        .filter((tab) => !isEmptyTab(tab))
        .map((tab) => {
          const view = activeLayoutView(tab);
          return {
            id: tab.id,
            viewId: view?.id ?? null,
            title: tabLabel(tab),
            route: view?.route ?? "",
            surfaceId: view?.surfaceId ?? null,
            active: tab.id === layout.activeTabId,
          };
        });
    },
    focusTab: (tabId) => {
      const store = useWorkspaceStore.getState();
      const layout = store.layout;
      const direct = layoutTabs(layout).find((t) => t.id === tabId);
      const targetTab =
        direct ?? layoutTabs(layout).find((t) => dockTreeViews(t.root).some((v) => v.id === tabId));
      if (targetTab) {
        const view = store.selectTab(targetTab.id);
        if (view?.route) {
          window.dispatchEvent(
            new CustomEvent(openRouteEvent, { detail: { route: view.route, newTab: false } }),
          );
        }
        return { focused: targetTab.id, title: tabLabel(targetTab), route: view?.route ?? "" };
      }
      if (!store.focusView(tabId)) {
        throw new Error(`Tab "${tabId}" was not found.`);
      }
      return { focused: tabId };
    },
    closeTab: (tabId) => {
      const store = useWorkspaceStore.getState();
      const closedTab = store.closeTab(tabId);
      if (!closedTab && !store.closeView(tabId)) {
        throw new Error(`Tab "${tabId}" was not found or cannot be closed.`);
      }
      return { closed: tabId };
    },
    splitPane: (paneId, direction) => {
      const store = useWorkspaceStore.getState();
      const targetPane = paneId || store.layout.focusedPaneId;
      const dockDir = direction === "vertical" ? "down" : "right";
      const created = store.splitPane(targetPane, dockDir);
      if (!created) {
        throw new Error(`Could not split pane "${targetPane}".`);
      }
      return { split: true, paneId: created, direction };
    },
    resizeSplit: (splitId, ratio) => {
      const clamped = Math.max(0.15, Math.min(0.85, ratio));
      useWorkspaceStore.getState().updateSplitRatio(splitId, clamped);
      return { splitId, ratio: clamped };
    },
    notify: (message, tone = "info") => {
      notify({ message, ...(tone === "error" ? { tone: "error" } : {}) });
      return { notified: true };
    },
    uiState: () => {
      const layout = useWorkspaceStore.getState().layout;
      const paneIds: string[] = [];
      const splitIds: string[] = [];
      const paneTrees = layoutTabs(layout).map((tab) => ({
        tabId: tab.id,
        focusedPaneId: tab.focusedPaneId,
        root: summarizeDockNode(tab.root, paneIds, splitIds),
      }));
      return {
        pathname: window.location.pathname,
        search: window.location.search,
        activeTabId: layout.activeTabId ?? null,
        focusedPaneId: layout.focusedPaneId,
        paneIds,
        splitIds,
        paneTrees,
        tabs: allLayoutViews(layout).map((v) => ({
          id: v.id,
          title: v.title,
          route: v.route,
        })),
      };
    },
    getSettings: (section) => {
      const state = useDevicePreferences.getState().state;
      if (!state) return { ready: false, values: {} };
      const needle = section?.toLowerCase() ?? "";
      const values = Object.fromEntries(
        settingDefinitions
          .filter(({ id }) => id.toLowerCase().includes(needle))
          .map(({ id }) => [id, resolveSetting(state, id).value]),
      );
      return { ready: true, ...(section ? { section } : {}), values };
    },
    updateSettings: async (patch) => {
      const entries = Object.entries(patch);
      for (const [key, value] of entries) {
        if (!ALLOWED_SETTING_KEYS.has(key)) {
          throw new Error(
            `Setting "${key}" cannot be modified by agents. Allowed settings: ${[...ALLOWED_SETTING_KEYS].join(", ")}.`,
          );
        }
        if (!settingFits(key, value))
          throw new Error(`${JSON.stringify(value)} is not a value of ${key}. ${SETTING_VALUES}`);
      }
      const updated: string[] = [];
      for (const [key, value] of entries) {
        await writeDevicePreference(key, value as never);
        updated.push(key);
      }
      return { updated };
    },
    setStatus: async ({ text, emoji, presence }) => {
      const patch: Record<string, unknown> = {};
      if (
        presence === "online" ||
        presence === "idle" ||
        presence === "dnd" ||
        presence === "offline"
      ) {
        patch.chosen = presence;
      }
      if (text !== undefined) patch.custom_text = text;
      if (emoji !== undefined) patch.custom_emoji = emoji;
      const setStatus = statusControl();
      if (!setStatus) throw new Error("Status control is not connected in this session.");
      return { updated: true, status: await setStatus(patch) };
    },
  };
}

const themeHandler: NativeDomainHandler = async (action, input) => {
  if (action === "get") {
    const snap = appThemeSnapshot();
    return jsonResult({
      mode: cachedAppThemeMode() ?? snap.mode,
      resolved: snap.mode,
      themeId: snap.themeId,
    });
  }
  if (action === "set") {
    const raw = String(input.theme ?? "")
      .trim()
      .toLowerCase();
    const normalized: AppThemeMode | null =
      raw === "dark" || raw === "misty-dark"
        ? "dark"
        : raw === "light" || raw === "misty-light"
          ? "light"
          : raw === "system" || raw === "auto"
            ? "system"
            : null;
    if (!normalized) {
      return textResult(`Unknown theme "${raw}". Supported themes: dark, light, system.`, true);
    }
    await writeDevicePreference("app.appearance.theme", normalized as never);
    const snap = applyAppTheme(normalized);
    return jsonResult({ theme: normalized, resolved: snap.mode, themeId: snap.themeId });
  }
  return textResult(`Unknown theme action "${action}".`, true);
};

const NO_SERVER =
  "No terminal of the project open in Build runs a dev server that Misty can see. A server you started yourself opens with browser_open.";

export const previewHandler: NativeDomainHandler = async (action, input) => {
  const target = usePreviewTarget.getState().target;
  if (action === "list") {
    if (!target)
      return jsonResult({
        previews: [],
        note: "No project is open in Build, so nothing is listed.",
      });
    const previews = await livePreviews(target);
    return jsonResult({
      workspace: target.workspace,
      root: target.root,
      previews: previews.map(({ url, terminal }) => ({ url, terminal })),
      ...(previews.length ? {} : { note: NO_SERVER }),
    });
  }
  if (action === "open") {
    const rawUrl = String(input.url ?? "").trim();
    if (!rawUrl) return textResult("Provide a url to open in preview.", true);
    let parsed: URL;
    try {
      parsed = new URL(rawUrl);
    } catch {
      return textResult(`Invalid preview URL "${rawUrl}".`, true);
    }
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return textResult("Preview URLs must use http:// or https://.", true);
    }
    if (!isLocalOrigin(parsed.origin)) {
      return textResult(
        `Preview URL "${rawUrl}" must target localhost, 127.0.0.1, or [::1] on port 1024-65535. Open other addresses with browser_open.`,
        true,
      );
    }
    if (!target) {
      return textResult(
        "No focused Build workspace is active to host a live preview. Open other web pages with browser_open.",
        true,
      );
    }
    // A preview belongs to the terminal that runs its server. Any other address would open a page that fails.
    const running = await livePreviews(target);
    const found = previewAt(running, parsed.origin);
    if (!found)
      return textResult(
        running.length
          ? `No terminal of this project runs a server at ${parsed.origin}. Running now: ${running.map((preview) => preview.url).join(", ")}.`
          : NO_SERVER,
        true,
      );
    if (usePreviewTarget.getState().target !== target)
      return textResult("Another project was opened in Build meanwhile. Try again.", true);
    try {
      target.open(found.terminalId, found.url);
    } catch (reason) {
      return textResult(`Failed to open workspace preview: ${errorText(reason)}`, true);
    }
    return jsonResult({
      opened: found.url,
      workspace: target.workspace,
      ...(parsed.pathname + parsed.search === "/"
        ? {}
        : { note: "A preview starts on the server's first page. The owner can go on from there." }),
    });
  }
  return textResult(`Unknown preview action "${action}".`, true);
};

const fallbackBuildHandler: NativeDomainHandler = () =>
  textResult("Build controls are not connected in this window.", true);

/**
 * Exhaustive window action handler table typed against the generated `WindowAction` union.
 * Missing any action in `app`, `build`, `theme`, or `preview` fails `tsc`.
 */
export function createWindowActionHandlers(
  appControl: AppControlHost,
  getBuildHandler: () => NativeDomainHandler = () => fallbackBuildHandler,
): Record<WindowAction, WindowActionHandler> {
  const withApp = (ctx: MistyToolContext): MistyToolContext => ({
    ...ctx,
    app: ctx.app ?? appControl,
    native: {
      build: getBuildHandler(),
      theme: themeHandler,
      preview: previewHandler,
      ...ctx.native,
    },
  });
  return {
    "app.ui_state": (input, ctx) => WINDOW_ACTION_HANDLERS["app.ui_state"](input, withApp(ctx)),
    "app.navigate": (input, ctx) => WINDOW_ACTION_HANDLERS["app.navigate"](input, withApp(ctx)),
    "app.settings_get": (input, ctx) =>
      WINDOW_ACTION_HANDLERS["app.settings_get"](input, withApp(ctx)),
    "app.settings_update": (input, ctx) =>
      WINDOW_ACTION_HANDLERS["app.settings_update"](input, withApp(ctx)),
    "app.notify": (input, ctx) => WINDOW_ACTION_HANDLERS["app.notify"](input, withApp(ctx)),
    "theme.get": (input, ctx) => themeHandler("get", input, ctx),
    "theme.set": (input, ctx) => themeHandler("set", input, ctx),
    "preview.list": (input, ctx) => previewHandler("list", input, ctx),
    "preview.open": (input, ctx) => previewHandler("open", input, ctx),
    "build.list_folders": (input, ctx) =>
      (ctx.native?.build ?? getBuildHandler())("list_folders", input, withApp(ctx)),
    "build.add_folder": (input, ctx) =>
      (ctx.native?.build ?? getBuildHandler())("add_folder", input, withApp(ctx)),
    "build.list_threads": (input, ctx) =>
      (ctx.native?.build ?? getBuildHandler())("list_threads", input, withApp(ctx)),
    "build.create_thread": (input, ctx) =>
      (ctx.native?.build ?? getBuildHandler())("create_thread", input, withApp(ctx)),
    "build.open_thread": (input, ctx) =>
      (ctx.native?.build ?? getBuildHandler())("open_thread", input, withApp(ctx)),
  };
}

let cachedRouter: DomainRouter<MistyToolContext> | null = null;
let cachedAppControl: AppControlHost | null = null;
let cachedWindowHandlers: Record<WindowAction, WindowActionHandler> | null = null;

/**
 * Lazily builds the window tool router (never at module load time).
 * If construction fails, logs the error and returns `null` so the app keeps running
 * with window tools reported as unavailable.
 */
export function loadWindowToolRouter(
  buildRouter: () => DomainRouter<MistyToolContext> = createMistyToolRouter,
): DomainRouter<MistyToolContext> | null {
  if (buildRouter === createMistyToolRouter && cachedRouter) {
    return cachedRouter;
  }
  try {
    const router = buildRouter();
    if (buildRouter === createMistyToolRouter) {
      cachedRouter = router;
    }
    return router;
  } catch (err) {
    console.error("[useMistyDomainTools] Failed to initialize window tool router:", err);
    return null;
  }
}

let cachedBuildHandler: () => NativeDomainHandler = () => fallbackBuildHandler;

export function useMistyDomainTools(
  spaceId: string | undefined,
  buildHandler?: NativeDomainHandler,
) {
  const spaceIdRef = useRef(spaceId);
  spaceIdRef.current = spaceId;
  const buildHandlerRef = useRef(buildHandler);
  buildHandlerRef.current = buildHandler;
  cachedBuildHandler = () => buildHandlerRef.current ?? fallbackBuildHandler;

  useEffect(() => {
    const router = loadWindowToolRouter();
    if (!router) {
      void invoke("space_tools_withdraw").catch(() => undefined);
      return undefined;
    }

    if (!cachedAppControl) {
      cachedAppControl = createAppControlHost();
    }
    if (!cachedWindowHandlers) {
      cachedWindowHandlers = createWindowActionHandlers(cachedAppControl, () =>
        cachedBuildHandler(),
      );
    }
    const appControl = cachedAppControl;
    const windowHandlers = cachedWindowHandlers;

    const lifetime = new AbortController();
    const stopServing = serveSpaceTools();
    const defs = router.tools();
    const handlers: Record<string, LocalToolHandler> = {};

    for (const def of defs) {
      handlers[`app.misty.${def.name}`] = async ({ input, runId, signal }) => {
        const current = await checkDomainOwner(runId, signal, lifetime.signal);
        const agent = await agentOfRun(runId).catch(() => null);
        current();
        return router.call(def.name, input, {
          spaceId: spaceIdRef.current ?? "",
          agent,
          app: appControl,
          windowHandlers,
          native: {
            build: cachedBuildHandler(),
            theme: themeHandler,
            preview: previewHandler,
          },
        });
      };
    }

    offerSpaceTools(handlers);
    void invoke("space_tools_offer", {
      tools: defs.map((d) => ({
        name: d.name,
        description: d.description,
        inputSchema: d.inputSchema,
        annotations: d.annotations,
      })),
    }).catch(() => undefined);

    return () => {
      lifetime.abort();
      withdrawSpaceTools(Object.keys(handlers));
      void invoke("space_tools_withdraw").catch(() => undefined);
      stopServing();
    };
  }, []);
}
