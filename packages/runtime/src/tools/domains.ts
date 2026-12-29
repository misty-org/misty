import type { DirectSpaceClients } from "../api_client.js";
import type { ToolResult } from "../standard.js";
import {
  requireCatalogAction,
  VALID_DESKTOP_PAGES,
  validateDomainsAgainstCatalog,
  WRITABLE_SETTING_ALLOWLIST,
  type WindowAction,
} from "./catalog.js";
import {
  createDomainRouter,
  jsonResult,
  textResult,
  type BaseToolContext,
  type DomainAction,
  type DomainRouter,
  type DomainSpec,
} from "./router.js";

export const NATIVE_DOMAIN_NAMES = ["build", "preview", "theme"] as const;

export type NativeDomainName = (typeof NATIVE_DOMAIN_NAMES)[number];

export type NativeDomainHandler = (
  action: string,
  input: Record<string, unknown>,
  ctx: MistyToolContext,
) => Promise<ToolResult> | ToolResult;

export interface AppControlHost {
  openArtifact(
    spaceId: string,
    artifactId: string,
    kind?: "docs" | "sheets" | "slides" | "whiteboard" | "page",
  ): Promise<unknown> | unknown;
  openChannel(spaceId: string, channelId: string): Promise<unknown> | unknown;
  openTeam(spaceId: string, teamId: string): Promise<unknown> | unknown;
  navigate?(route: string, newTab?: boolean): Promise<unknown> | unknown;
  listTabs(): Promise<unknown> | unknown;
  focusTab(tabId: string): Promise<unknown> | unknown;
  closeTab(tabId: string): Promise<unknown> | unknown;
  splitPane?(paneId: string, direction: "horizontal" | "vertical"): Promise<unknown> | unknown;
  resizeSplit?(splitId: string, ratio: number): Promise<unknown> | unknown;
  notify(message: string, tone?: "info" | "success" | "warning" | "error"): Promise<unknown> | unknown;
  uiState(): Promise<unknown> | unknown;
  getSettings?(section?: string): Promise<unknown> | unknown;
  updateSettings?(patch: Record<string, unknown>): Promise<unknown> | unknown;
  setStatus?(status: { text?: string; emoji?: string; presence?: string }): Promise<unknown> | unknown;
}

export type WindowActionHandler = (
  input: Record<string, unknown>,
  ctx: MistyToolContext,
) => Promise<ToolResult> | ToolResult;

export interface MistyToolContext extends BaseToolContext {
  clients?: DirectSpaceClients;
  native?: Partial<Record<NativeDomainName, NativeDomainHandler>>;
  app?: AppControlHost;
  windowHandlers?: Record<WindowAction, WindowActionHandler>;
}

const str = (input: Record<string, unknown>, key: string): string => String(input[key] ?? "").trim();
const optStr = (input: Record<string, unknown>, key: string): string | undefined =>
  typeof input[key] === "string" && input[key].trim() ? input[key].trim() : undefined;

function desktopRouteForPage(page: string, spaceId: string): string {
  const sp = encodeURIComponent(spaceId);
  switch (page) {
    case "work":
      return "/build";
    case "tasks":
      return `/spaces/${sp}/tasks`;
    case "social":
      return `/spaces/${sp}/chat`;
    case "library":
      return `/spaces/${sp}/artifacts`;
    default:
      return `/${page}`;
  }
}

async function invokeNative(
  domain: NativeDomainName,
  action: string,
  input: Record<string, unknown>,
  ctx: MistyToolContext,
): Promise<ToolResult> {
  const handler = ctx.native?.[domain];
  if (!handler) {
    return textResult(`The ${domain} host handler is not connected in this session.`, true);
  }
  return handler(action, input, ctx);
}

/**
 * Exhaustive map of every window-owned action (`app.*`, `theme.*`, `preview.*`).
 * Typed against the generated `WindowAction` union so missing any handler fails `tsc`.
 */
export const WINDOW_ACTION_HANDLERS: Record<WindowAction, WindowActionHandler> = {
  "app.ui_state": async (_input, ctx) => {
    if (!ctx.app) return textResult("App UI control is not connected in this session.", true);
    return jsonResult(await ctx.app.uiState());
  },
  "app.navigate": async (input, ctx) => {
    if (!ctx.app?.navigate) {
      return textResult("App navigation is not connected in this session.", true);
    }
    const rawPage = str(input, "page").toLowerCase();
    const page = rawPage === "work" ? "build" : rawPage;
    if (!VALID_DESKTOP_PAGES.has(page)) {
      return textResult(
        `Unknown desktop page "${rawPage}". Valid pages: ${[...VALID_DESKTOP_PAGES].join(", ")}.`,
        true,
      );
    }
    if ((page === "tasks" || page === "social" || page === "library") && !ctx.spaceId) {
      return textResult(
        `Cannot open "${page}": no Space is active in this window. Switch to a Space first.`,
        true,
      );
    }
    return jsonResult(
      await ctx.app.navigate(desktopRouteForPage(page, ctx.spaceId), input.newTab !== false),
    );
  },
  "app.settings_get": async (input, ctx) => {
    if (!ctx.app?.getSettings) {
      return textResult("App settings reader is not connected in this session.", true);
    }
    return jsonResult(await ctx.app.getSettings(optStr(input, "key")));
  },
  "app.settings_update": async (input, ctx) => {
    if (!ctx.app?.updateSettings) {
      return textResult("App settings writer is not connected in this session.", true);
    }
    const key = str(input, "key");
    if (!WRITABLE_SETTING_ALLOWLIST.has(key)) {
      return textResult(`Setting "${key}" cannot be modified by agents.`, true);
    }
    return jsonResult(await ctx.app.updateSettings({ [key]: input.value }));
  },
  "app.notify": async (input, ctx) => {
    if (!ctx.app) return textResult("App UI control is not connected in this session.", true);
    const title = str(input, "title");
    const body = optStr(input, "body");
    return jsonResult(await ctx.app.notify(body ? `${title}: ${body}` : title, "info"));
  },
  "theme.get": (input, ctx) => invokeNative("theme", "get", input, ctx),
  "theme.set": (input, ctx) => invokeNative("theme", "set", input, ctx),
  "preview.list": (input, ctx) => invokeNative("preview", "list", input, ctx),
  "preview.open": (input, ctx) => invokeNative("preview", "open", input, ctx),
  "build.list_folders": (input, ctx) => invokeNative("build", "list_folders", input, ctx),
  "build.add_folder": (input, ctx) => invokeNative("build", "add_folder", input, ctx),
  "build.list_threads": (input, ctx) => invokeNative("build", "list_threads", input, ctx),
  "build.create_thread": (input, ctx) => invokeNative("build", "create_thread", input, ctx),
  "build.open_thread": (input, ctx) => invokeNative("build", "open_thread", input, ctx),
};

/** One window action as an agent sees it. The catalog says what it takes, so the two can't differ. */
function windowAction(fullName: WindowAction, signature?: string): DomainAction<MistyToolContext> {
  const [domain, name] = fullName.split(".") as [string, string];
  const spec = requireCatalogAction(domain, name);
  return {
    name,
    summary: spec.summary,
    ...(signature ? { signature } : {}),
    ...(spec.safety === "read" ? { readOnly: true } : {}),
    safety: spec.safety,
    inputSchema: spec.input_schema,
    execute(input, ctx) {
      const override = ctx.windowHandlers?.[fullName];
      if (override) return override(input, ctx);
      return WINDOW_ACTION_HANDLERS[fullName](input, ctx);
    },
  };
}

/**
 * Builds the window-hosted domains (`app`, `preview`, `theme`).
 * All Space, Library, Tasks, Memory, Calendar, Pages, Bots, Automations, and headless
 * Docs/Sheets/Slides/Notebook actions run on the background host.
 */
export function createMistyDomains(): DomainSpec<MistyToolContext>[] {
  const app: DomainSpec<MistyToolContext> = {
    name: "app",
    description:
      "Control the Misty desktop app UI: read UI state, open valid desktop pages, manage allowlisted preferences, and notify.",
    actions: [
      windowAction("app.ui_state"),
      windowAction("app.navigate", "(page, newTab?)"),
      windowAction("app.settings_get", "(key?)"),
      windowAction("app.settings_update", "(key, value)"),
      windowAction("app.notify", "(title, body?)"),
    ],
  };

  const preview: DomainSpec<MistyToolContext> = {
    name: "preview",
    description: "Inspect workspace preview URLs and open a URL in the workspace preview pane.",
    actions: [windowAction("preview.list"), windowAction("preview.open", "(url)")],
  };

  const theme: DomainSpec<MistyToolContext> = {
    name: "theme",
    description: "Inspect and switch the Misty desktop appearance theme.",
    actions: [windowAction("theme.get"), windowAction("theme.set", "(theme)")],
  };

  const build: DomainSpec<MistyToolContext> = {
    name: "build",
    description:
      "Manage personal Build folders and threads on this computer: list folders, add a linked folder, list threads, create a thread, and open it.",
    actions: [
      windowAction("build.list_folders"),
      windowAction("build.add_folder", "(path, name?)"),
      windowAction("build.list_threads", "(folderId?, includeArchived?)"),
      windowAction("build.create_thread", "(folderId?, path?, title?, mode?, engine?, open?)"),
      windowAction("build.open_thread", "(threadId, newTab?)"),
    ],
  };

  const domains: DomainSpec<MistyToolContext>[] = [app, build, preview, theme];
  validateDomainsAgainstCatalog(domains);
  return domains;
}

export function createMistyToolRouter(): DomainRouter<MistyToolContext> {
  return createDomainRouter(createMistyDomains());
}
