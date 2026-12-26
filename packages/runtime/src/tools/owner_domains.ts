import type { DirectSpaceClients, MemoryOrigin } from "../api_client.js";
import type { ToolResult } from "../standard.js";
import { requireCatalogAction } from "./catalog.js";
import { jsonResult, textResult, type DomainAction, type DomainSpec } from "./router.js";
import type { MistyToolContext } from "./domains.js";

const str = (input: Record<string, unknown>, key: string): string => String(input[key] ?? "").trim();
const optStr = (input: Record<string, unknown>, key: string): string | undefined =>
  typeof input[key] === "string" && input[key].trim() ? input[key].trim() : undefined;
const optNum = (input: Record<string, unknown>, key: string): number | undefined =>
  typeof input[key] === "number" && Number.isFinite(input[key]) ? input[key] : undefined;
const optBool = (input: Record<string, unknown>, key: string): boolean | undefined =>
  typeof input[key] === "boolean" ? input[key] : undefined;

const ORIGIN_SCHEMA = {
  type: "string",
  enum: ["you", "agent", "website", "teammate"],
};

function requireClients(ctx: MistyToolContext): DirectSpaceClients {
  if (!ctx.clients) throw new Error("No Misty server connection is configured for this tool call.");
  return ctx.clients;
}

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

export function createOwnerDomains(): DomainSpec<MistyToolContext>[] {
  const memory: DomainSpec<MistyToolContext> = {
    name: "memory",
    description: "What Misty remembers for the owner: search it, read one memory, keep a fact, or forget one.",
    actions: [
      catalogAction(
        "memory",
        "recall",
        { query: { type: "string" }, limit: { type: "number" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx).memory.recall(str(input, "query"), optNum(input, "limit"))),
        "(query)",
      ),
      catalogAction("memory", "open", { id: { type: "string" } }, async (input, ctx) =>
        jsonResult(await requireClients(ctx).memory.open(str(input, "id"))),
      ),
      catalogAction(
        "memory",
        "remember",
        {
          text: { type: "string" },
          subjects: { type: "array", items: { type: "string" } },
          replacesId: { type: "string" },
          title: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).memory.remember({
              text: str(input, "text"),
              subjects: Array.isArray(input.subjects) ? input.subjects.map(String) : [],
              replacesId: optStr(input, "replacesId"),
              title: optStr(input, "title"),
            }),
          ),
        "(text)",
      ),
      catalogAction("memory", "forget", { id: { type: "string" } }, async (input, ctx) => {
        await requireClients(ctx).memory.forget(str(input, "id"));
        return textResult("Forgotten. The owner can bring it back for 30 days.");
      }),
    ],
  };

  const calendar: DomainSpec<MistyToolContext> = {
    name: "calendar",
    description: "Owner's private Misty Calendar: events, due items, work sessions, usable hours, and shortfalls.",
    actions: [
      catalogAction(
        "calendar",
        "read",
        {
          from: { type: "string" },
          to: { type: "string" },
          includeSuggestions: { type: "boolean" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).calendar.read({
              from: str(input, "from"),
              to: str(input, "to"),
              includeSuggestions: optBool(input, "includeSuggestions"),
            }),
          ),
        "(from, to)",
      ),
      catalogAction(
        "calendar",
        "availability",
        {
          from: { type: "string" },
          to: { type: "string" },
          minMinutes: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).calendar.availability({
              from: str(input, "from"),
              to: str(input, "to"),
              minMinutes: optNum(input, "minMinutes"),
            }),
          ),
        "(from, to)",
      ),
      catalogAction(
        "calendar",
        "change",
        {
          note: { type: "string" },
          items: { type: "array", items: { type: "object" } },
          requestId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).calendar.change({
              note: optStr(input, "note"),
              items: input.items as unknown[],
              requestId: optStr(input, "requestId"),
            }),
          ),
        "(items, note?)",
      ),
      catalogAction(
        "calendar",
        "undo",
        {
          changeId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx).calendar.undo(str(input, "changeId"))),
        "(changeId)",
      ),
    ],
  };

  const pages: DomainSpec<MistyToolContext> = {
    name: "pages",
    description: "Owner's private Markdown pages attached to Bot reports or calendar sessions.",
    actions: [
      catalogAction(
        "pages",
        "list",
        {
          botId: { type: "string" },
          jobId: { type: "string" },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).pages.list({
              botId: optStr(input, "botId"),
              jobId: optStr(input, "jobId"),
              limit: optNum(input, "limit"),
            }),
          ),
      ),
      catalogAction(
        "pages",
        "get",
        { pageId: { type: "string" } },
        async (input, ctx) => jsonResult(await requireClients(ctx).pages.get(str(input, "pageId"))),
        "(pageId)",
      ),
      catalogAction(
        "pages",
        "create",
        {
          title: { type: "string" },
          body: { type: "string" },
          sources: { type: "array", items: { type: "object" } },
          notChecked: { type: "array", items: { type: "string" } },
          calendarEventId: { type: "string" },
          origin: ORIGIN_SCHEMA,
          sourceDetail: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).pages.create({
              title: str(input, "title"),
              body: typeof input.body === "string" ? input.body : "",
              sources: Array.isArray(input.sources) ? input.sources : undefined,
              notChecked: Array.isArray(input.notChecked)
                ? (input.notChecked as string[])
                : undefined,
              calendarEventId: optStr(input, "calendarEventId"),
              origin: optStr(input, "origin") as MemoryOrigin | undefined,
              sourceDetail: optStr(input, "sourceDetail"),
            }),
          ),
        "(title, body)",
      ),
      catalogAction(
        "pages",
        "update",
        {
          pageId: { type: "string" },
          title: { type: "string" },
          body: { type: "string" },
          sources: { type: "array", items: { type: "object" } },
          notChecked: { type: "array", items: { type: "string" } },
          revision: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).pages.update(str(input, "pageId"), {
              title: optStr(input, "title"),
              body: typeof input.body === "string" ? input.body : undefined,
              sources: Array.isArray(input.sources) ? input.sources : undefined,
              notChecked: Array.isArray(input.notChecked)
                ? (input.notChecked as string[])
                : undefined,
              revision: Number(input.revision),
            }),
          ),
        "(pageId, revision)",
      ),
      catalogAction(
        "pages",
        "trash",
        { pageId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx).pages.trash(str(input, "pageId"))),
        "(pageId)",
      ),
      catalogAction(
        "pages",
        "add_to_library",
        {
          pageId: { type: "string" },
          spaceId: { type: "string" },
          name: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).pages.addToLibrary(str(input, "pageId"), {
              spaceId: str(input, "spaceId"),
              name: optStr(input, "name"),
            }),
          ),
        "(pageId, spaceId)",
      ),
    ],
  };

  const bots: DomainSpec<MistyToolContext> = {
    name: "bots",
    description: "Inspect owner's Bots, ask read-only questions, delegate jobs, and read job history.",
    actions: [
      catalogAction("bots", "list", {}, async (_input, ctx) =>
        jsonResult(await requireClients(ctx).bots.list()),
      ),
      catalogAction(
        "bots",
        "get",
        { botId: { type: "string" } },
        async (input, ctx) => jsonResult(await requireClients(ctx).bots.get(str(input, "botId"))),
        "(botId)",
      ),
      catalogAction(
        "bots",
        "ask",
        { toBotId: { type: "string" }, question: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).bots.ask({
              toBotId: str(input, "toBotId"),
              question: str(input, "question"),
            }),
          ),
        "(toBotId, question)",
      ),
      catalogAction(
        "bots",
        "delegate",
        {
          toBotId: { type: "string" },
          prompt: { type: "string" },
          spaceIds: { type: "array", items: { type: "string" } },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).bots.delegate({
              toBotId: str(input, "toBotId"),
              prompt: str(input, "prompt"),
              spaceIds: Array.isArray(input.spaceIds) ? (input.spaceIds as string[]) : undefined,
            }),
          ),
        "(toBotId, prompt)",
      ),
      catalogAction(
        "bots",
        "job_history",
        {
          botId: { type: "string" },
          jobId: { type: "string" },
          turnId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).bots.jobHistory({
              botId: str(input, "botId"),
              jobId: optStr(input, "jobId"),
              turnId: optStr(input, "turnId"),
            }),
          ),
        "(botId, jobId?)",
      ),
    ],
  };

  const automations: DomainSpec<MistyToolContext> = {
    name: "automations",
    description: "Manage server-synced Bot schedule automations and run history.",
    actions: [
      catalogAction(
        "automations",
        "list",
        { botId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx).automations.list({ botId: optStr(input, "botId") })),
      ),
      catalogAction(
        "automations",
        "get",
        { automationId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx).automations.get(str(input, "automationId"))),
        "(automationId)",
      ),
      catalogAction(
        "automations",
        "save",
        {
          automationId: { type: "string" },
          botId: { type: "string" },
          deviceId: { type: "string" },
          name: { type: "string" },
          cronExpr: { type: "string" },
          timezone: { type: "string" },
          prompt: { type: "string" },
          scriptText: { type: "string" },
          scriptTools: { type: "array", items: { type: "string" } },
          timeLimitSeconds: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).automations.save({
              automationId: optStr(input, "automationId"),
              botId: str(input, "botId"),
              deviceId: str(input, "deviceId"),
              name: str(input, "name"),
              cronExpr: str(input, "cronExpr"),
              timezone: optStr(input, "timezone"),
              prompt: typeof input.prompt === "string" ? input.prompt : undefined,
              scriptText: typeof input.scriptText === "string" ? input.scriptText : undefined,
              scriptTools: Array.isArray(input.scriptTools)
                ? (input.scriptTools as string[])
                : undefined,
              timeLimitSeconds: optNum(input, "timeLimitSeconds"),
            }),
          ),
        "(botId, deviceId, name, cronExpr)",
      ),
      catalogAction(
        "automations",
        "set_enabled",
        { automationId: { type: "string" }, enabled: { type: "boolean" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).automations.setEnabled(
              str(input, "automationId"),
              input.enabled === true,
            ),
          ),
        "(automationId, enabled)",
      ),
      catalogAction(
        "automations",
        "trash",
        { automationId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx).automations.trash(str(input, "automationId"))),
        "(automationId)",
      ),
      catalogAction(
        "automations",
        "run_now",
        { automationId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx).automations.runNow(str(input, "automationId"))),
        "(automationId)",
      ),
      catalogAction(
        "automations",
        "history",
        { automationId: { type: "string" }, limit: { type: "number" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx).automations.history(
              str(input, "automationId"),
              optNum(input, "limit"),
            ),
          ),
        "(automationId, limit?)",
      ),
    ],
  };

  return [memory, calendar, pages, bots, automations];
}
