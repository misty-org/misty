import type { DirectSpaceClients } from "../api_client.js";
import type { ToolResult } from "../standard.js";
import {
  ACTION_CATALOG,
  requireCatalogAction,
  VALID_DESKTOP_PAGES,
  validateDomainsAgainstCatalog,
  WRITABLE_SETTING_ALLOWLIST,
} from "./catalog.js";
import {
  createNativeDomains,
  NATIVE_DOMAIN_NAMES,
  type NativeDomainHandler,
  type NativeDomainName,
} from "./native_domains.js";
import { createOwnerDomains } from "./owner_domains.js";
import {
  createDomainRouter,
  jsonResult,
  textResult,
  type BaseToolContext,
  type DomainAction,
  type DomainRouter,
  type DomainSpec,
} from "./router.js";
import { createSpaceDomains } from "./space_domains.js";

export { createNativeDomains, NATIVE_DOMAIN_NAMES, type NativeDomainHandler, type NativeDomainName };

export type EditorDomainName = "docs" | "sheets" | "slides" | "notebook" | "whiteboard";

export interface EditorHandler {
  (action: string, input: Record<string, unknown>, ctx: MistyToolContext): Promise<ToolResult> | ToolResult;
}

export interface DraftMessageOptions {
  spaceId: string;
  replyToMessageId?: string;
  threadRootId?: string;
  mentionId?: string;
}

export interface AppControlHost {
  openArtifact(
    spaceId: string,
    artifactId: string,
    kind?: Exclude<EditorDomainName, "notebook"> | "page",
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

export interface MistyToolContext extends BaseToolContext {
  /** Host-only. Stage a private suggestion for a human to review and send in Team. */
  draftMessage?: (channelId: string, text: string, options?: DraftMessageOptions) => Promise<void>;
  clients?: DirectSpaceClients;
  editors?: Partial<Record<EditorDomainName, EditorHandler>>;
  native?: Partial<Record<NativeDomainName, NativeDomainHandler>>;
  app?: AppControlHost;
  readLocalFile?: (path: string) => Promise<Uint8Array>;
}

const str = (input: Record<string, unknown>, key: string): string => String(input[key] ?? "").trim();
const optStr = (input: Record<string, unknown>, key: string): string | undefined =>
  typeof input[key] === "string" && input[key].trim() ? input[key].trim() : undefined;

function catalogAction(
  domain: string,
  name: string,
  properties: Record<string, unknown>,
  execute: (input: Record<string, unknown>, ctx: MistyToolContext) => Promise<ToolResult> | ToolResult,
  signature?: string,
): DomainAction<MistyToolContext> {
  const spec = requireCatalogAction(domain, name);
  return {
    name,
    summary: spec.summary,
    ...(signature ? { signature } : {}),
    ...(spec.safety === "read" ? { readOnly: true } : {}),
    safety: spec.safety,
    inputSchema: {
      type: "object",
      properties,
      required: [...spec.required_fields],
      additionalProperties: false,
    },
    execute,
  };
}

function editorAction(
  domain: Exclude<EditorDomainName, "whiteboard">,
  name: string,
  properties: Record<string, unknown>,
  signature?: string,
): DomainAction<MistyToolContext> {
  return catalogAction(
    domain,
    name,
    properties,
    async (input, ctx) => {
      const handler = ctx.editors?.[domain];
      if (!handler) {
        return textResult(`The ${domain} live editor handler is not connected in this session.`, true);
      }
      return handler(name, input, ctx);
    },
    signature,
  );
}

function desktopRouteForPage(page: string, spaceId: string): string {
  const sp = encodeURIComponent(spaceId);
  switch (page) {
    case "tasks":
      return `/spaces/${sp}/tasks`;
    case "calendar":
      return "/tasks?view=calendar";
    case "library":
      return `/spaces/${sp}/artifacts`;
    default:
      return `/${page}`;
  }
}

export function createMistyDomains(): DomainSpec<MistyToolContext>[] {
  const docs: DomainSpec<MistyToolContext> = {
    name: "docs",
    description: "Live collaborative Misty Docs (.docx/.odt/.rtf) editor.",
    actions: [
      editorAction(
        "docs",
        "read",
        { spaceId: { type: "string" }, artifactId: { type: "string" } },
        "(spaceId, artifactId)",
      ),
      editorAction(
        "docs",
        "find",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          query: { type: "string" },
          matchCase: { type: "boolean" },
        },
        "(spaceId, artifactId, query)",
      ),
      editorAction(
        "docs",
        "edit",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          baseVersion: { type: "number" },
          ops: { type: "array", minItems: 1, items: { type: "object" } },
        },
        "(spaceId, artifactId, ops)",
      ),
      editorAction(
        "docs",
        "render",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          page: { type: "number" },
        },
        "(spaceId, artifactId, page?)",
      ),
      editorAction(
        "docs",
        "export",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          format: { type: "string" },
          saveName: { type: "string" },
        },
        "(spaceId, artifactId, format?)",
      ),
    ],
  };

  const sheets: DomainSpec<MistyToolContext> = {
    name: "sheets",
    description: "Live collaborative Misty Sheets (.xlsx/.ods/.csv) spreadsheet editor.",
    actions: [
      editorAction(
        "sheets",
        "read",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          sheet: { type: "string" },
          range: { type: "string" },
        },
        "(spaceId, artifactId, sheet?, range?)",
      ),
      editorAction(
        "sheets",
        "edit",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          baseVersion: { type: "number" },
          ops: { type: "array", minItems: 1, items: { type: "object" } },
        },
        "(spaceId, artifactId, ops)",
      ),
    ],
  };

  const slides: DomainSpec<MistyToolContext> = {
    name: "slides",
    description: "Live collaborative Misty Slides (.pptx) presentation editor.",
    actions: [
      editorAction(
        "slides",
        "read",
        { spaceId: { type: "string" }, artifactId: { type: "string" } },
        "(spaceId, artifactId)",
      ),
      editorAction(
        "slides",
        "edit",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          baseVersion: { type: "number" },
          ops: { type: "array", minItems: 1, items: { type: "object" } },
        },
        "(spaceId, artifactId, ops)",
      ),
      editorAction(
        "slides",
        "render",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          slideIndex: { type: "number" },
        },
        "(spaceId, artifactId, slideIndex?)",
      ),
    ],
  };

  const page = { spaceId: { type: "string" }, artifactId: { type: "string" } };
  const notebook: DomainSpec<MistyToolContext> = {
    name: "notebook",
    description:
      "Notebooks and pages of a Space's Library, like a wiki. A notebook holds pages, docs, sheets, slides and whiteboards. Pages are read and written in Markdown: headings, lists, to-dos, tables, code, quotes and links. What you make is private to your owner unless it goes into a notebook.",
    actions: [
      editorAction(
        "notebook",
        "create",
        {
          spaceId: { type: "string" },
          title: { type: "string" },
          kind: { type: "string", enum: ["page", "notebook"] },
          notebookId: { type: "string" },
          markdown: { type: "string" },
        },
        "(spaceId, title, kind?, notebookId?, markdown?)",
      ),
      editorAction("notebook", "read", page, "(spaceId, artifactId)"),
      editorAction(
        "notebook",
        "write",
        {
          ...page,
          markdown: { type: "string" },
          find: { type: "string" },
          all: { type: "boolean" },
          mode: { type: "string", enum: ["append", "replace"] },
        },
        "(spaceId, artifactId, markdown, find?, all?, mode?)",
      ),
      editorAction(
        "notebook",
        "move",
        { ...page, notebookId: { type: "string" } },
        "(spaceId, artifactId, notebookId?)",
      ),
    ],
  };

  const app: DomainSpec<MistyToolContext> = {
    name: "app",
    description:
      "Control the Misty desktop app UI: read UI state, open valid desktop pages, manage allowlisted preferences, and notify.",
    actions: [
      catalogAction("app", "ui_state", {}, async (_input, ctx) => {
        if (!ctx.app) return textResult("App UI control is not connected in this session.", true);
        return jsonResult(await ctx.app.uiState());
      }),
      catalogAction(
        "app",
        "navigate",
        {
          page: { type: "string", enum: [...ACTION_CATALOG.valid_desktop_pages] },
          newTab: { type: "boolean" },
        },
        async (input, ctx) => {
          if (!ctx.app?.navigate) {
            return textResult("App navigation is not connected in this session.", true);
          }
          const page = str(input, "page");
          if (!VALID_DESKTOP_PAGES.has(page)) {
            return textResult(`Unknown desktop page "${page}".`, true);
          }
          return jsonResult(
            await ctx.app.navigate(desktopRouteForPage(page, ctx.spaceId), input.newTab !== false),
          );
        },
        "(page, newTab?)",
      ),
      catalogAction(
        "app",
        "settings_get",
        { key: { type: "string" } },
        async (input, ctx) => {
          if (!ctx.app?.getSettings) {
            return textResult("App settings reader is not connected in this session.", true);
          }
          return jsonResult(await ctx.app.getSettings(optStr(input, "key")));
        },
      ),
      catalogAction(
        "app",
        "settings_update",
        {
          key: { type: "string", enum: [...ACTION_CATALOG.writable_setting_allowlist] },
          value: { type: ["string", "number", "boolean"] },
        },
        async (input, ctx) => {
          if (!ctx.app?.updateSettings) {
            return textResult("App settings writer is not connected in this session.", true);
          }
          const key = str(input, "key");
          if (!WRITABLE_SETTING_ALLOWLIST.has(key)) {
            return textResult(`Setting "${key}" cannot be modified by agents.`, true);
          }
          return jsonResult(await ctx.app.updateSettings({ [key]: input.value }));
        },
        "(key, value)",
      ),
      catalogAction(
        "app",
        "notify",
        { title: { type: "string" }, body: { type: "string" } },
        async (input, ctx) => {
          if (!ctx.app) return textResult("App UI control is not connected in this session.", true);
          const title = str(input, "title");
          const body = optStr(input, "body");
          return jsonResult(await ctx.app.notify(body ? `${title}: ${body}` : title, "info"));
        },
        "(title, body?)",
      ),
    ],
  };

  const domains: DomainSpec<MistyToolContext>[] = [
    docs,
    sheets,
    slides,
    notebook,
    ...createSpaceDomains(),
    ...createOwnerDomains(),
    app,
    ...createNativeDomains(),
  ];

  validateDomainsAgainstCatalog(domains);
  return domains;
}

export function createMistyToolRouter(): DomainRouter<MistyToolContext> {
  return createDomainRouter(createMistyDomains());
}
