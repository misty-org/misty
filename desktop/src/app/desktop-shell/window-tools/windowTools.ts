import type { buildTools as BuildTools } from "@features/build/buildTools";
import { usePreviewTarget } from "@features/agents/work/previewTarget";
import { openSettings } from "@features/settings";
import {
  applyAppTheme,
  appThemeSnapshot,
  cachedAppThemeMode,
  type AppThemeMode,
} from "@features/settings/appTheme";
import {
  resolveSetting,
  settingDefinitions,
  settingFits,
  useDevicePreferences,
  writeDevicePreference,
} from "@features/settings/preferenceAccess";
import type { WindowAction } from "@misty/agent-kit/tools/windowActionsGenerated";
import { notify } from "@misty-ui/desktop";
import { errorText } from "@shared/lib/format";
import {
  allLayoutViews,
  layoutTabs,
  useWorkspaceStore,
  type WorkspaceDockNode,
} from "@app/windows";
import { isLocalOrigin, livePreviews, previewAt } from "./livePreviews";
import { hubTools } from "./hubTools";
import { inboxTools } from "./inboxTools";
import { openPage, routeOfPage } from "./openPage";
import { ownTools } from "./ownTools";
import { tabTools } from "./tabTools";
import { terminalTools } from "./terminalTools";
import { toolkitTools } from "./toolkitTools";
import { windowsTools } from "./windowsTools";

/** What the window shows when an agent asks. */
export interface Shown {
  spaceId: string | undefined;
  buildScope: string;
}

/** What the window shows, and who asks. */
export interface Here extends Shown {
  /** The run that asks. */
  runId: string;
  /** Nobody waits for the answer anymore. */
  cancelled(): boolean;
}

type Input = Record<string, unknown>;
/** Carries out one action and gives what the agent reads. What it throws, the agent reads as an error. */
export type WindowTool = (input: Input, here: Here) => unknown;
/** The actions of one part of the window. */
export type WindowTools = Partial<Record<WindowAction, WindowTool>>;

function paneTree(node: WorkspaceDockNode, paneIds: string[], splitIds: string[]): unknown {
  if (node.type === "leaf") {
    paneIds.push(node.id);
    const { type, id, activeViewId, views } = node;
    return { type, id, activeViewId, viewIds: views.map((view) => view.id) };
  }
  splitIds.push(node.id);
  const { type, id, direction, ratio } = node;
  const first = paneTree(node.first, paneIds, splitIds);
  return { type, id, direction, ratio, first, second: paneTree(node.second, paneIds, splitIds) };
}

function openNamedPage(page: string, spaceId: string | undefined, newTab: boolean) {
  if (page === "settings") {
    openSettings();
    return { opened: "/settings", newTab: false, modal: "settings", section: null };
  }
  return openPage(routeOfPage(page, spaceId), newTab);
}

const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");

/** What a setting takes, in words. */
function valuesOf(key: string): string {
  const setting = settingDefinitions.find(({ id }) => id === key);
  if (setting?.enum) return setting.enum.map((value) => JSON.stringify(value)).join(", ");
  if (setting?.type === "number") return `a number from ${setting.min} to ${setting.max}`;
  return setting?.type === "string"
    ? `text of up to ${setting.maxLength ?? 100} characters`
    : "true or false";
}

/** Settings that the app keeps outside its own list. They load with the first call. */
const otherSettings = async () => (await import("./hub/moreSettings")).moreSettings;

const NO_SERVER =
  "No terminal of the project open in Build runs a dev server that Misty can see. A server you started yourself opens with browser_open.";

async function openPreview(rawUrl: string) {
  if (!URL.canParse(rawUrl)) throw new Error(`Invalid preview URL "${rawUrl}".`);
  const { origin, pathname, search } = new URL(rawUrl);
  if (!isLocalOrigin(origin))
    throw new Error(
      `Preview URL "${rawUrl}" must target localhost, 127.0.0.1, or [::1] on port 1024-65535. Open other addresses with browser_open.`,
    );
  const { target } = usePreviewTarget.getState();
  if (!target)
    throw new Error(
      "No focused Build workspace is active to host a live preview. Open other web pages with browser_open.",
    );
  // A preview belongs to the terminal that runs its server. Any other address would open a page that fails.
  const running = await livePreviews(target);
  const found = previewAt(running, origin);
  if (!found)
    throw new Error(
      running.length
        ? `No terminal of this project runs a server at ${origin}. Running now: ${running.map(({ url }) => url).join(", ")}.`
        : NO_SERVER,
    );
  if (usePreviewTarget.getState().target !== target)
    throw new Error("Another project was opened in Build meanwhile. Try again.");
  try {
    target.open(found.terminalId, found.url);
  } catch (reason) {
    throw new Error(`Failed to open workspace preview: ${errorText(reason)}`);
  }
  return {
    opened: found.url,
    workspace: target.workspace,
    ...(pathname + search === "/"
      ? {}
      : { note: "A preview starts on the server's first page. The owner can go on from there." }),
  };
}

/** Build's own tools load with the first call, since they bring Build's code. */
const build =
  (name: keyof typeof BuildTools): WindowTool =>
  async (input, { buildScope }) => {
    const { buildTools } = await import("@features/build/buildTools");
    return buildTools[name](input, { buildScope, open: openPage });
  };

/**
 * Everything an agent can do in this window. Misty's background program lists these tools for agents, and has
 * checked the permissions and the input against the tool's schema before a call gets here.
 */
export const windowTools: Record<WindowAction, WindowTool> = {
  "app.ui_state": () => {
    const { layout } = useWorkspaceStore.getState();
    const paneIds: string[] = [];
    const splitIds: string[] = [];
    const paneTrees = layoutTabs(layout).map((tab) => ({
      tabId: tab.id,
      focusedPaneId: tab.focusedPaneId,
      root: paneTree(tab.root, paneIds, splitIds),
    }));
    return {
      pathname: window.location.pathname,
      search: window.location.search,
      activeTabId: layout.activeTabId ?? null,
      focusedPaneId: layout.focusedPaneId,
      paneIds,
      splitIds,
      paneTrees,
      tabs: allLayoutViews(layout).map(({ id, title, route }) => ({ id, title, route })),
    };
  },

  "app.navigate": ({ page, newTab }, { spaceId }) =>
    openNamedPage(String(page), spaceId, newTab !== false),

  "app.settings_get": async ({ key }) => {
    const { state } = useDevicePreferences.getState();
    if (!state) return { ready: false, values: {} };
    const section = text(key);
    const values = Object.fromEntries(
      settingDefinitions
        .filter(({ id }) => id.toLowerCase().includes(section.toLowerCase()))
        .map(({ id }) => [id, resolveSetting(state, id).value]),
    );
    const others = await otherSettings();
    await Promise.all(
      Object.entries(others)
        .filter(([id]) => id.toLowerCase().includes(section.toLowerCase()))
        // One that can't be read now doesn't keep the others back.
        .map(async ([id, setting]) => {
          values[id] = (await Promise.resolve(setting.read()).catch(() => null)) as never;
        }),
    );
    const whole =
      Object.hasOwn(others, section) || settingDefinitions.some(({ id }) => id === section);
    return {
      ready: true,
      ...(section ? { section } : {}),
      values,
      ...(whole ? { takes: others[section]?.takes ?? valuesOf(section) } : {}),
    };
  },

  "app.settings_update": async (input) => {
    const key = text(input.key);
    const { value } = input;
    const others = await otherSettings();
    const other = Object.hasOwn(others, key) ? others[key] : undefined;
    if (other) {
      if (!other.fits(value))
        throw new Error(
          `${JSON.stringify(value)} is not a value of ${key}. It takes ${other.takes}.`,
        );
      await other.write(value);
      return { updated: [key] };
    }
    if (!settingFits(key, value))
      throw new Error(
        `${JSON.stringify(value)} is not a value of ${key}. It takes ${valuesOf(key)}.`,
      );
    await writeDevicePreference(key, value as never);
    return { updated: [key] };
  },

  "app.notify": ({ title, body }) => {
    notify({ message: [text(title), text(body)].filter(Boolean).join(": ") });
    return { notified: true };
  },

  "theme.get": () => {
    const { mode, themeId } = appThemeSnapshot();
    return { mode: cachedAppThemeMode() ?? mode, resolved: mode, themeId };
  },

  "theme.set": async ({ theme }) => {
    await writeDevicePreference("app.appearance.theme", theme as never);
    const { mode, themeId } = applyAppTheme(theme as AppThemeMode);
    return { theme, resolved: mode, themeId };
  },

  "preview.list": async () => {
    const { target } = usePreviewTarget.getState();
    if (!target)
      return { previews: [], note: "No project is open in Build, so nothing is listed." };
    const previews = await livePreviews(target);
    return {
      workspace: target.workspace,
      root: target.root,
      previews: previews.map(({ url, terminal }) => ({ url, terminal })),
      ...(previews.length ? {} : { note: NO_SERVER }),
    };
  },

  "preview.open": ({ url }) => openPreview(text(url)),

  "build.list_folders": build("listFolders"),
  "build.add_folder": build("addFolder"),
  "build.list_threads": build("listThreads"),
  "build.create_thread": build("createThread"),
  "build.open_thread": build("openThread"),
  "build.update_thread": build("updateThread"),
  "build.update_folder": build("updateFolder"),
  "build.remove_folder": build("removeFolder"),

  ...tabTools,
  ...toolkitTools,
  ...windowsTools,
  ...terminalTools,
  ...inboxTools,
  ...hubTools,
  ...ownTools,
};
