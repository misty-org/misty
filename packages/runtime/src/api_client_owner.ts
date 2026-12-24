import { MistyError } from "./errors.js";
import type {
  AutomationsClient,
  BotsClient,
  CalendarClient,
  MemoryClient,
  MemoryFileItem,
  MemoryFileSearchHit,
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

export function createOwnerClients(http: HttpTransportHelpers): {
  memory: MemoryClient;
  calendar: CalendarClient;
  pages: PagesClient;
  automations: AutomationsClient;
  bots: BotsClient;
} {
  const memory: MemoryClient = {
    async list(options) {
      const qs = queryString({
        space_id: options?.spaceId,
        prefix: options?.prefix,
        include_teammates: options?.includeTeammates,
        include_trashed: options?.includeTrash,
      });
      return http.unwrapArray<MemoryFileItem>(
        await http.requestJson(`/v1/me/memory-files${qs}`),
        "files",
      );
    },
    get: (fileId) =>
      http.requestJson<MemoryFileItem>(`/v1/me/memory-files/${encodeURIComponent(fileId)}`),
    async readByPath(input) {
      const files = await memory.list({
        spaceId: input.spaceId,
        prefix: input.path,
        includeTeammates: true,
      });
      const match = files.find(
        (file) =>
          file.path === input.path &&
          (input.ownerUserId === undefined || file.owner_user_id === input.ownerUserId),
      );
      if (!match) {
        throw new MistyError("not_found", `Memory file "${input.path}" was not found.`);
      }
      return memory.get(match.id);
    },
    async search(input) {
      const qs = queryString({
        q: input.query,
        space_id: input.spaceId,
        include_teammates: input.includeTeammates,
        limit: input.limit,
      });
      return http.unwrapArray<MemoryFileSearchHit>(
        await http.requestJson(`/v1/me/memory-files/search${qs}`),
        "hits",
      );
    },
    write: (input) =>
      http.sendJson<MemoryFileItem>("/v1/me/memory-files", "PUT", {
        space_id: input.spaceId,
        path: input.path,
        content: input.content,
        ...(input.expectedVersion === undefined ? {} : { expected_version: input.expectedVersion }),
        ...(input.origin === undefined ? {} : { origin: input.origin }),
        ...(input.sourceDetail === undefined ? {} : { source_detail: input.sourceDetail }),
      }),
    move: (fileId, input) =>
      http.sendJson<MemoryFileItem>(`/v1/me/memory-files/${encodeURIComponent(fileId)}/move`, "POST", {
        ...(input.targetSpaceId === undefined ? {} : { target_space_id: input.targetSpaceId }),
        target_path: input.targetPath,
        expected_version: input.expectedVersion,
      }),
    trash: (fileId, expectedVersion) =>
      http.sendJson<MemoryFileItem>(`/v1/me/memory-files/${encodeURIComponent(fileId)}/trash`, "POST", {
        expected_version: expectedVersion,
      }),
    restore: (fileId) =>
      http.sendJson<MemoryFileItem>(`/v1/me/memory-files/${encodeURIComponent(fileId)}/restore`, "POST", {
        expected_version: 0,
      }),
    requestPublic: (fileId, input) =>
      http.sendJson<Record<string, unknown>>(
        `/v1/me/memory-files/${encodeURIComponent(fileId)}/request-public`,
        "POST",
        {
          expected_version: input.expectedVersion,
          ...(input.reason === undefined ? {} : { reason: input.reason }),
        },
      ),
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
