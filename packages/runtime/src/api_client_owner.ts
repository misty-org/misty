import { MistyError } from "./errors.js";
import type {
  AutomationsClient,
  BotsClient,
  CalendarClient,
  MemoryClient,
  MemoryHit,
  PagesClient,
} from "./api_client_types.js";

export interface HttpTransportHelpers {
  requestJson<T>(path: string, init?: RequestInit): Promise<T>;
  sendJson<T>(path: string, method: string, body?: unknown, extraHeaders?: Record<string, string>): Promise<T>;
  unwrapArray<T>(res: unknown, ...keys: string[]): T[];
}

function queryString(params: Record<string, string | number | boolean | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === "" || value === false) continue;
    search.set(key, String(value));
  }
  const encoded = search.toString();
  return encoded ? `?${encoded}` : "";
}

/** The start of a memory's ID says what it is. */
function memoryPath(id: string): string {
  const list = { fact: "memory-facts", evt: "memory-events", mf: "memory-files" }[id.split("_")[0] ?? ""];
  if (!list) throw new MistyError("not_found", "Give an ID that memory recall returned.");
  return `/v1/me/${list}/${encodeURIComponent(id)}`;
}

export function createOwnerClients(http: HttpTransportHelpers): {
  memory: MemoryClient;
  calendar: CalendarClient;
  pages: PagesClient;
  automations: AutomationsClient;
  bots: BotsClient;
} {
  const memory: MemoryClient = {
    recall: async (query, limit) =>
      http.unwrapArray<MemoryHit>(
        await http.sendJson("/v1/me/memory-recall", "POST", { asked: query, ...(limit ? { limit } : {}) }),
        "hits",
      ),
    open: (id) => http.requestJson<Record<string, unknown>>(memoryPath(id)),
    remember: (input) =>
      input.title
        ? http.sendJson("/v1/me/memory-offers", "POST", { title: input.title, content: input.text })
        : http.sendJson("/v1/me/memory-facts", "POST", {
            statement: input.text,
            about: (input.subjects ?? []).map((name) => ({ name })),
            ...(input.replacesId ? { replaces_id: input.replacesId } : {}),
          }),
    async forget(id) {
      const path = memoryPath(id);
      if (!id.startsWith("mf_")) return void (await http.requestJson(path, { method: "DELETE" }));
      const file = await http.requestJson<{ version: number }>(path);
      await http.sendJson(`${path}/trash`, "POST", { expected_version: file.version });
    },
  };

  const calendar: CalendarClient = {
    read: (input) => {
      const qs = queryString({
        from: input.from,
        to: input.to,
        include_suggestions: input.includeSuggestions,
      });
      return http.requestJson<Record<string, unknown>>(`/v1/me/calendar/range${qs}`);
    },
    availability: (input) => {
      const qs = queryString({
        from: input.from,
        to: input.to,
        min_minutes: input.minMinutes,
      });
      return http.requestJson<Record<string, unknown>>(`/v1/me/calendar/availability${qs}`);
    },
    change: (input) =>
      http.sendJson<Record<string, unknown>>(
        "/v1/me/calendar/changes",
        "POST",
        {
          items: input.items.map((raw) => {
            if (!raw || typeof raw !== "object" || Array.isArray(raw)) return raw;
            const item = raw as Record<string, unknown>;
            const { event_id, recurrence, revision, ...rest } = item;
            return {
              ...rest,
              ...(event_id !== undefined && rest.id === undefined ? { id: event_id } : {}),
              ...(recurrence !== undefined && rest.recurrence_json === undefined
                ? { recurrence_json: recurrence }
                : {}),
              ...(revision !== undefined && rest.expected_revision === undefined
                ? { expected_revision: revision }
                : {}),
            };
          }),
          ...(input.note === undefined ? {} : { note: input.note }),
        },
        input.requestId ? { "Idempotency-Key": input.requestId } : undefined,
      ),
    undo: (changeId) =>
      http.sendJson<Record<string, unknown>>(
        `/v1/me/calendar/changes/${encodeURIComponent(changeId)}/undo`,
        "POST",
        {},
      ),
  };

  const pages: PagesClient = {
    async list(options) {
      const qs = queryString({
        bot_id: options?.botId,
        job_id: options?.jobId,
        limit: options?.limit,
      });
      return http.unwrapArray<Record<string, unknown>>(
        await http.requestJson(`/v1/me/pages${qs}`),
        "pages",
      );
    },
    get: (pageId) =>
      http.requestJson<Record<string, unknown>>(`/v1/me/pages/${encodeURIComponent(pageId)}`),
    create: (input) =>
      http.sendJson<Record<string, unknown>>("/v1/me/pages", "POST", {
        title: input.title,
        body: input.body,
        ...(input.sources === undefined ? {} : { sources_json: input.sources }),
        ...(input.notChecked === undefined ? {} : { not_checked_json: input.notChecked }),
        ...(input.origin === undefined ? {} : { origin: input.origin }),
        ...(input.sourceDetail === undefined ? {} : { source_detail: input.sourceDetail }),
      }),
    update: (pageId, input) =>
      http.sendJson<Record<string, unknown>>(`/v1/me/pages/${encodeURIComponent(pageId)}`, "PATCH", {
        expected_revision: input.revision,
        ...(input.title === undefined ? {} : { title: input.title }),
        ...(input.body === undefined ? {} : { body: input.body }),
        ...(input.sources === undefined ? {} : { sources_json: input.sources }),
        ...(input.notChecked === undefined ? {} : { not_checked_json: input.notChecked }),
      }),
    trash: (pageId) =>
      http.sendJson<Record<string, unknown>>(
        `/v1/me/pages/${encodeURIComponent(pageId)}/trash`,
        "POST",
        {},
      ),
    addToLibrary: (pageId, input) =>
      http.sendJson<Record<string, unknown>>(
        `/v1/me/pages/${encodeURIComponent(pageId)}/add-to-library`,
        "POST",
        {
          space_id: input.spaceId,
          ...(input.name === undefined ? {} : { name: input.name }),
        },
      ),
  };

  const automations: AutomationsClient = {
    async list(options) {
      const qs = queryString({ bot_id: options?.botId });
      return http.unwrapArray<Record<string, unknown>>(
        await http.requestJson(`/v1/me/automations${qs}`),
        "automations",
      );
    },
    get: (automationId) =>
      http.requestJson<Record<string, unknown>>(
        `/v1/me/automations/${encodeURIComponent(automationId)}`,
      ),
    save: (input) => {
      const sharedBody = {
        device_id: input.deviceId,
        name: input.name,
        cron_expr: input.cronExpr,
        ...(input.timezone === undefined ? {} : { timezone: input.timezone }),
        ...(input.prompt === undefined ? {} : { instructions: input.prompt }),
        ...(input.scriptText === undefined ? {} : { script_text: input.scriptText }),
        ...(input.scriptTools === undefined ? {} : { script_tools_json: input.scriptTools }),
        ...(input.timeLimitSeconds === undefined ? {} : { time_limit_seconds: input.timeLimitSeconds }),
      };
      if (input.automationId) {
        return http.sendJson<Record<string, unknown>>(
          `/v1/me/automations/${encodeURIComponent(input.automationId)}`,
          "PATCH",
          sharedBody,
        );
      }
      return http.sendJson<Record<string, unknown>>("/v1/me/automations", "POST", {
        bot_id: input.botId,
        ...sharedBody,
      });
    },
    setEnabled: (automationId, enabled) =>
      http.sendJson<Record<string, unknown>>(
        `/v1/me/automations/${encodeURIComponent(automationId)}/enabled`,
        "POST",
        { enabled },
      ),
    trash: (automationId) =>
      http.sendJson<Record<string, unknown>>(
        `/v1/me/automations/${encodeURIComponent(automationId)}/trash`,
        "POST",
        {},
      ),
    runNow: (automationId) =>
      http.sendJson<Record<string, unknown>>(
        `/v1/me/automations/${encodeURIComponent(automationId)}/run-now`,
        "POST",
        {},
      ),
    async history(automationId, limit) {
      const qs = queryString({ limit });
      return http.unwrapArray<Record<string, unknown>>(
        await http.requestJson(`/v1/me/automations/${encodeURIComponent(automationId)}/runs${qs}`),
        "runs",
      );
    },
  };

  const bots: BotsClient = {
    async list() {
      return http.unwrapArray<Record<string, unknown>>(
        await http.requestJson("/v1/me/bots"),
        "bots",
      );
    },
    get: (botId) =>
      http.requestJson<Record<string, unknown>>(`/v1/me/bots/${encodeURIComponent(botId)}`),
    ask: (input) =>
      http.sendJson<Record<string, unknown>>("/v1/me/bots/exchanges/ask", "POST", {
        kind: "ask",
        to_bot_id: input.toBotId,
        request_text: input.question,
      }),
    delegate: (input) =>
      http.sendJson<Record<string, unknown>>("/v1/me/bots/exchanges/delegate", "POST", {
        kind: "delegate",
        to_bot_id: input.toBotId,
        request_text: input.prompt,
      }),
    jobHistory: (input) => {
      if (input.jobId) {
        return http.requestJson<Record<string, unknown>>(
          `/v1/me/bots/${encodeURIComponent(input.botId)}/jobs/${encodeURIComponent(input.jobId)}`,
        );
      }
      const qs = queryString({ turn_id: input.turnId });
      return http.requestJson<Record<string, unknown>>(
        `/v1/me/bots/${encodeURIComponent(input.botId)}/jobs${qs}`,
      );
    },
  };

  return { memory, calendar, pages, automations, bots };
}
