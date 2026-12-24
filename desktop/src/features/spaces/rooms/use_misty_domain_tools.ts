import { useEffect } from "react";
import {
  createDirectSpaceClients,
  createMistyToolRouter,
  jsonResult,
  paginate,
  textResult,
  type AppControlHost,
  type EditorHandler,
  type NativeDomainHandler,
} from "@misty/runtime";
import { notify } from "@misty/ui";
import type { LocalToolHandler } from "@/features/agents";
import { httpRequest } from "@/api/client/http";
import { resolveRequiredAPIBase } from "@/api/client/request";
import { readDeviceHeaders } from "@/api/client/device_headers";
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
  effectiveValues,
  useDevicePreferences,
  writeDevicePreference,
} from "@/features/settings/preference_access";
import { openRouteEvent } from "@/shared/lib/open_route";
import { errorText } from "@/shared/lib/format";
import { draftForRun } from "@/features/spaces/chat/mcp_message_draft";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import { agentOfRun } from "@/features/spaces/rooms/run_agent";
import {
  isOfficeAgentDomain,
  isOfficeMutatingAction,
  publishOfficeEditEvent,
} from "./office_agent_sync";
import {
  offerSpaceTools,
  serveSpaceTools,
  withdrawSpaceTools,
} from "@/features/spaces/rooms/space_tool_server";
import { runCanvasAction } from "@/features/spaces/canvas/canvas_actions";
import { runWhiteboardAction } from "@/features/spaces/whiteboard/whiteboard_tools";
import { createDocsEditorHandler, createSlidesEditorHandler } from "./office_collab";
import { createSheetsEditorHandler } from "./office_sheets_editor";
import { endJsonSessions } from "./json_room_tools";
import { checkDomainOwner } from "./misty_domain_owner";
import { roomKinds, roomPath } from "./room_kinds";
import { statusControl } from "./status_control";

export const ALLOWED_SETTING_KEYS: ReadonlySet<string> = new Set([
  "appearance.theme",
  "appearance.font_size",
  "appearance.compact_sidebar",
  "editor.tab_size",
  "editor.word_wrap",
  "editor.minimap",
  "editor.line_numbers",
  "notifications.sound",
]);

export const VALID_DESKTOP_PAGES: ReadonlySet<string> = new Set([
  "work",
  "editor",
  "tasks",
  "calendar",
  "memory",
  "hub",
  "chats",
  "library",
  "browser",
  "files",
  "mobile",
  "settings",
]);

const REMOVED_DESKTOP_PAGES: ReadonlySet<string> = new Set([
  "automations",
  "plugins",
  "activity",
  "shell",
]);

const LOCAL_PREVIEW_ORIGIN_RE = /^https?:\/\/(?:localhost|127\.0\.0\.1|\[::1\]):([1-9]\d{3,4})$/;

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

function isValidLocalPreviewOrigin(origin: string): boolean {
  const match = LOCAL_PREVIEW_ORIGIN_RE.exec(origin);
  if (!match || match[0] !== origin) return false;
  const port = Number(match[1]);
  return port >= 1024 && port <= 65535;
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

export function createAppControlHost(): AppControlHost {
  const openRoute = (route: string, newTab = true) => {
    if (!route.startsWith("/")) {
      throw new Error(
        `Cannot open "${route}" with app.navigate: only in-app Misty routes starting with "/" are supported. Use browser tools (screen_open / browser_navigate) for external web URLs.`,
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
    openProject: (spaceId, projectId) =>
      openRoute(
        `/spaces/${encodeURIComponent(spaceId)}/tasks?project=${encodeURIComponent(projectId)}`,
      ),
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
      const all = effectiveValues(state) as Record<string, unknown>;
      if (!section) return { ready: true, values: all };
      const needle = section.toLowerCase();
      const filtered = Object.fromEntries(
        Object.entries(all).filter(([k]) => k.toLowerCase().includes(needle)),
      );
      return { ready: true, section, values: filtered };
    },
    updateSettings: async (patch) => {
      const entries = Object.entries(patch);
      for (const [key] of entries) {
        if (!ALLOWED_SETTING_KEYS.has(key)) {
          throw new Error(
            `Setting "${key}" cannot be modified by agents. Allowed settings: ${[...ALLOWED_SETTING_KEYS].join(", ")}.`,
          );
        }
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

function createCanvasRouterHandler(runId: string): EditorHandler {
  return async (action, input, ctx) => {
    const targetSpaceId =
      typeof input.spaceId === "string" && input.spaceId.trim()
        ? input.spaceId.trim()
        : ctx.spaceId;
    if (action === "list") {
      const all = await artifactsAPI.list(targetSpaceId);
      return jsonResult(
        paginate(
          all.filter((a) => roomKinds.canvas.opens(a.name)),
          input,
        ),
      );
    }
    if (action === "create") {
      const raw = String(input.name ?? "Untitled.canvas").trim();
      const name = raw.endsWith(".canvas") ? raw : `${raw}.canvas`;
      const created = await artifactsAPI.create(
        targetSpaceId,
        name,
        new Blob([roomKinds.canvas.starter], { type: roomKinds.canvas.mime }),
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    return runCanvasAction(targetSpaceId, runId, action, input);
  };
}

function createWhiteboardRouterHandler(runId: string): EditorHandler {
  return async (action, input, ctx) => {
    if (action === "list") {
      const all = await artifactsAPI.list(ctx.spaceId);
      return jsonResult(
        paginate(
          all.filter((a) => roomKinds.whiteboard.opens(a.name)),
          input,
        ),
      );
    }
    if (action === "create") {
      const raw = String(input.name ?? "Untitled.excalidraw").trim();
      const name = /\.excalidraw$/i.test(raw) ? raw : `${raw}.excalidraw`;
      const created = await artifactsAPI.create(
        ctx.spaceId,
        name,
        new Blob([roomKinds.whiteboard.starter], { type: roomKinds.whiteboard.mime }),
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    return runWhiteboardAction(ctx.spaceId, runId, action, input);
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
  if (action === "list") {
    const snap = appThemeSnapshot();
    return jsonResult({
      themes: ["dark", "light", "system"],
      active: cachedAppThemeMode() ?? snap.mode,
      resolved: snap.mode,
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

export const previewHandler: NativeDomainHandler = async (action, input) => {
  const target = usePreviewTarget.getState().target;
  if (action === "list") {
    return jsonResult({
      workspace: target?.workspace ?? null,
      root: target?.root ?? null,
      available: Boolean(target),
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
    if (!isValidLocalPreviewOrigin(parsed.origin)) {
      return textResult(
        `Preview URL "${rawUrl}" must target localhost, 127.0.0.1, or [::1] on port 1024-65535. Use browser tools for external URLs.`,
        true,
      );
    }
    if (!target) {
      return textResult(
        "No focused Work workspace is active to host a live preview. Use browser tools (screen_open / browser_navigate) for general web pages.",
        true,
      );
    }
    const rawTerminal = typeof input.terminalId === "string" ? input.terminalId.trim() : "";
    const terminalId =
      rawTerminal &&
      rawTerminal.startsWith("mode-terminal-") &&
      !rawTerminal.startsWith("mode-terminal-scratch-")
        ? rawTerminal
        : `mode-terminal-preview-${target.workspace}`;
    try {
      target.open(terminalId, parsed.origin);
    } catch (reason) {
      return textResult(`Failed to open workspace preview: ${errorText(reason)}`, true);
    }
    return jsonResult({
      opened: parsed.origin,
      url: parsed.toString(),
      terminalId,
      workspace: target.workspace,
    });
  }
  return textResult(`Unknown preview action "${action}".`, true);
};

const router = createMistyToolRouter();
const docsHandler = createDocsEditorHandler();
const sheetsHandler = createSheetsEditorHandler();
const slidesHandler = createSlidesEditorHandler();
const appControl = createAppControlHost();

const editorNativeHandler: NativeDomainHandler = async (action, input) => {
  if (action !== "open") return textResult(`Unknown editor action "${action}".`, true);
  const path = typeof input.path === "string" ? input.path.trim() : "";
  if (!path) return textResult("Provide a file path to open in Editor.", true);
  const params = new URLSearchParams({ path });
  if (typeof input.line === "number" && Number.isFinite(input.line)) {
    params.set("line", String(Math.max(1, Math.floor(input.line))));
  }
  try {
    const result = await appControl.navigate?.(`/editor?${params.toString()}`, false);
    return jsonResult(result ?? { opened: `/editor?${params.toString()}` });
  } catch (reason) {
    return textResult(errorText(reason), true);
  }
};

export function useMistyDomainTools(spaceId: string | undefined) {
  useEffect(() => {
    if (!spaceId) return undefined;
    const lifetime = new AbortController();
    const stopServing = serveSpaceTools();
    const defs = router.tools();
    const handlers: Record<string, LocalToolHandler> = {};

    for (const def of defs) {
      handlers[`app.misty.${def.name}`] = async ({ input, runId, signal }) => {
        const action = typeof input.action === "string" ? input.action.trim() : "";
        const draftMessage =
          def.name === "spaces" && action === "message_send"
            ? draftForRun(runId, spaceId, signal, lifetime.signal)
            : undefined;
        const current = await checkDomainOwner(runId, spaceId, signal, lifetime.signal);
        const agent = await agentOfRun(runId).catch(() => null);
        const apiBase = await resolveRequiredAPIBase();
        current();
        const clients = createDirectSpaceClients({
          server: apiBase,
          spaceId,
          fetch: (...args) => {
            current();
            return httpRequest(...args);
          },
          headers: () => {
            current();
            return readDeviceHeaders();
          },
        });
        const result = await router.call(def.name, input, {
          spaceId,
          agent,
          draftMessage,
          clients,
          app: appControl,
          native: {
            theme: themeHandler,
            preview: previewHandler,
            editor: editorNativeHandler,
          },
          editors: {
            docs: docsHandler,
            sheets: sheetsHandler,
            slides: slidesHandler,
            canvas: createCanvasRouterHandler(runId),
            whiteboard: createWhiteboardRouterHandler(runId),
          },
        });
        if (
          !result.isError &&
          isOfficeAgentDomain(def.name) &&
          isOfficeMutatingAction(def.name, action)
        ) {
          const artifactId =
            typeof input.artifactId === "string"
              ? input.artifactId
              : typeof input.document === "string"
                ? input.document
                : typeof input.deck === "string"
                  ? input.deck
                  : typeof input.sheet === "string"
                    ? input.sheet
                    : undefined;
          publishOfficeEditEvent({
            spaceId,
            domain: def.name,
            artifactId,
            action,
            runId,
            timestamp: Date.now(),
          });
        }
        return result;
      };
    }

    offerSpaceTools(handlers);
    void invoke("space_tools_offer", {
      spaceId,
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
      endJsonSessions(spaceId);
      stopServing();
    };
  }, [spaceId]);
}
