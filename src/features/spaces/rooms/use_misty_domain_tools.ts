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
} from "@misty/sdk";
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
} from "@/features/app-windows";
import { isSettingsSection, openSettings } from "@/features/settings";
import {
  applyAppTheme,
  appThemeSnapshot,
  cachedAppThemeMode,
  type AppThemeMode,
} from "@/features/settings/preferences/app_theme";
import { spaceChatConversationPath } from "@/features/spaces/chat/chat_route";
import { usePreviewTarget } from "@/features/work/preview_target";
import {
  effectiveValues,
  useDevicePreferences,
  writeDevicePreference,
} from "@/features/settings/preference_access";
import { openRouteEvent } from "@/shared/lib/open_route";
import { draftForRun } from "@/features/spaces/chat/mcp_message_draft";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { announceArtifact } from "@/features/spaces/artifacts/artifact_events";
import { agentOfRun } from "@/features/spaces/apps/app_agents";
import { hubRunContext } from "@/features/spaces/agent_workspace/hub_orchestrator";
import {
  isOfficeAgentDomain,
  isOfficeMutatingAction,
  publishOfficeEditEvent,
} from "./office_agent_sync";
import {
  registerStandbyTools,
  serveAppTools,
  unregisterStandbyTools,
} from "@/features/spaces/apps/app_tool_server";
import { runCanvasAction } from "@/features/spaces/canvas/use_canvas_tools";
import { runWhiteboardAction } from "@/features/spaces/whiteboard/use_whiteboard_tools";
import { createDocsEditorHandler, createSlidesEditorHandler } from "./office_collab";
import { createSheetsEditorHandler } from "./office_sheets_editor";
import { checkDomainOwner } from "./misty_domain_owner";
import { roomKinds, roomPath } from "./room_kinds";

export type StatusControl = (patch: Record<string, unknown>) => Promise<unknown>;

let statusControl: StatusControl | null = null;

export function connectStatusControl(control: StatusControl) {
  statusControl = control;
  return () => {
    if (statusControl === control) statusControl = null;
  };
}

const BLOCKED_SETTING_KEYS = new Set([
  "password",
  "token",
  "secret",
  "credential",
  "recovery_key",
  "account",
]);

function createAppControlHost(): AppControlHost {
  const openRoute = (route: string, newTab = true) => {
    if (!route.startsWith("/")) {
      throw new Error(
        `Cannot open "${route}" with app.navigate: only in-app Misty routes starting with "/" are supported. Use browser tools (screen_open / browser_navigate) for external web URLs.`,
      );
    }
    const cleanPath = route.split(/[?#]/)[0] ?? route;
    if (cleanPath === "/settings" || cleanPath.startsWith("/settings/")) {
      const rawSection = cleanPath.slice("/settings/".length).split("/")[0] ?? "";
      const section = rawSection && isSettingsSection(rawSection) ? rawSection : undefined;
      openSettings(section);
      return { opened: route, newTab: false, modal: "settings", section: section ?? null };
    }
    const surface = workspaceSurfaceFromRoute(route);
    if (!surface) {
      throw new Error(
        `Cannot open "${route}": not a valid Misty workspace route. Use a supported view (library, docs, tasks, chat, dms, work, shell, activity, automations, plugins, skills, hub, settings) or app.open_artifact for a specific document.`,
      );
    }
    const beforeIds = new Set(allLayoutViews(useWorkspaceStore.getState().layout).map((v) => v.id));
    const background = newTab;
    window.dispatchEvent(
      new CustomEvent(openRouteEvent, { detail: { route, newTab, background } }),
    );
    const layout = useWorkspaceStore.getState().layout;
    const views = allLayoutViews(layout);
    const created = views.find((v) => !beforeIds.has(v.id) && v.route === route);
    const matched = created ?? views.find((v) => v.route === route);
    if (!matched) {
      throw new Error(`Failed to open "${route}" in the Misty workspace.`);
    }
    const ownerTab = layoutTabs(layout).find((t) =>
      dockTreeViews(t.root).some((v) => v.id === matched.id),
    );
    return {
      opened: route,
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
      return {
        pathname: window.location.pathname,
        search: window.location.search,
        activeTabId: layout.activeTabId ?? null,
        focusedPaneId: layout.focusedPaneId,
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
      const updated: string[] = [];
      for (const [key, value] of Object.entries(patch)) {
        const lower = key.toLowerCase();
        if ([...BLOCKED_SETTING_KEYS].some((b) => lower.includes(b))) {
          throw new Error(`Setting "${key}" cannot be modified by agents.`);
        }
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
      if (!statusControl) throw new Error("Status control is not connected in this session.");
      return { updated: true, status: await statusControl(patch) };
    },
  };
}

function createCanvasRouterHandler(runId: string): EditorHandler {
  return async (action, input, ctx) => {
    if (action === "list") {
      const all = await artifactsAPI.list(ctx.spaceId);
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
        ctx.spaceId,
        name,
        new Blob([roomKinds.canvas.starter], { type: roomKinds.canvas.mime }),
      );
      announceArtifact(created);
      return jsonResult(created);
    }
    return runCanvasAction(ctx.spaceId, runId, action, input);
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

const previewHandler: NativeDomainHandler = async (action, input) => {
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
    if (!target) {
      return textResult(
        "No focused Work workspace is active to host a live preview. Use browser tools (screen_open / browser_navigate) for general web pages.",
        true,
      );
    }
    const terminalId = typeof input.terminalId === "string" ? input.terminalId.trim() : "";
    if (!terminalId) {
      return textResult(
        "Opening a workspace preview requires a running workspace terminalId, or use browser tools (screen_open / browser_navigate) to view a URL.",
        true,
      );
    }
    target.open(terminalId, parsed.origin);
    return jsonResult({ opened: parsed.origin, terminalId, workspace: target.workspace });
  }
  return textResult(
    `Preview action "${action}" requires an active live preview handle; use browser tools (screen_open / browser_navigate) for interactive web inspection.`,
    true,
  );
};

const router = createMistyToolRouter();
const docsHandler = createDocsEditorHandler();
const sheetsHandler = createSheetsEditorHandler();
const slidesHandler = createSlidesEditorHandler();
const appControl = createAppControlHost();

export function useMistyDomainTools(spaceId: string | undefined) {
  useEffect(() => {
    if (!spaceId) return undefined;
    const lifetime = new AbortController();
    const stopServing = serveAppTools();
    const defs = router.tools().filter((d) => d.name !== "orchestration");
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
        const hub = agent ? await hubRunContext(spaceId, agent.id, def.name, input) : null;
        current();
        const result = await router.call(def.name, input, {
          ...(hub ? { orchestrator: hub } : {}),
          spaceId,
          agent,
          draftMessage,
          clients,
          app: appControl,
          native: {
            theme: themeHandler,
            preview: previewHandler,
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
            typeof input.document === "string"
              ? input.document
              : typeof input.artifactId === "string"
                ? input.artifactId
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

    registerStandbyTools(handlers);
    void invoke("space_app_tools_standby", {
      appId: "misty",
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
      unregisterStandbyTools(Object.keys(handlers));
      void invoke("space_app_tools_standby", { appId: "misty", spaceId, tools: [] }).catch(
        () => undefined,
      );
      stopServing();
    };
  }, [spaceId]);
}
