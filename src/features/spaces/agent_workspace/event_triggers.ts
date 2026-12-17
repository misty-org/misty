import type { WebhookTriggerDraft, WebhookTriggerRow, WebhookTriggerFilter } from "@misty/ui";
import { currentAPIBase } from "@/api/deployment/server_choice";
import { spaceRequest } from "@/features/spaces/api/api";
import { checkWorkflowOwner, workflowOwner } from "./workflow_files";

interface ServerTrigger {
  id: string;
  space_id: string;
  created_by: string;
  channel_id: string;
  target_device_id?: string;
  name: string;
  enabled: boolean;
  prompt_template: string;
  config_version: string;
  event_types: string[];
  branch_filter?: string;
  filters?: WebhookTriggerFilter[];
  signing_key?: string;
}
export type TriggerRecord = { row: WebhookTriggerRow; version: string };
const uuid = /^[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}$/i;
const validFilter = (f: WebhookTriggerFilter) =>
  f &&
  typeof f.path === "string" &&
  /^body(?:\.[A-Za-z0-9_-]+(?:\[\])?){0,15}$/.test(f.path) &&
  (f.op === "exists" ||
    (f.op === "in" &&
      Array.isArray(f.value) &&
      f.value.length &&
      f.value.every((v) => typeof v === "string")) ||
    (["equals", "notEquals", "startsWith"].includes(f.op) && typeof f.value === "string"));

function requireValid(condition: unknown): asserts condition {
  if (!condition) throw new Error("Invalid webhook response.");
}

// Keep the one-time key in this scope, out of React state, caches and links.
export function triggerSession(account: string, spaceId: string) {
  const owner = workflowOwner(account, spaceId);
  const base = currentAPIBase();
  const path = "/spaces/" + encodeURIComponent(spaceId) + "/event-triggers";
  const stop = new AbortController();
  let fresh: { id: string; key: string } | undefined;
  function check() {
    checkWorkflowOwner(owner);
    requireValid(
      !stop.signal.aborted &&
        base &&
        currentAPIBase() === base &&
        spaceId !== "." &&
        spaceId !== ".." &&
        !/[\\/]/.test(spaceId),
    );
  }
  function record(input: ServerTrigger): TriggerRecord {
    requireValid(
      input?.space_id === spaceId &&
        input.created_by === account &&
        /^wh_[a-zA-Z0-9_-]+$/.test(input.id) &&
        uuid.test(input.config_version) &&
        typeof input.channel_id === "string" &&
        input.channel_id &&
        typeof input.name === "string" &&
        typeof input.prompt_template === "string" &&
        typeof input.enabled === "boolean" &&
        (input.target_device_id === undefined || typeof input.target_device_id === "string") &&
        (!input.enabled || input.target_device_id) &&
        Array.isArray(input.event_types) &&
        input.event_types.every((v) => typeof v === "string") &&
        (input.branch_filter === undefined || typeof input.branch_filter === "string") &&
        (input.filters === undefined ||
          (Array.isArray(input.filters) &&
            input.filters.length <= 16 &&
            input.filters.every(validFilter))),
    );
    return {
      version: input.config_version,
      row: {
        id: input.id,
        channelId: input.channel_id,
        deviceId: input.target_device_id ?? "",
        name: input.name,
        prompt: input.prompt_template,
        enabled: input.enabled,
        filters: input.filters ?? [],
        eventTypes: input.event_types,
        branchFilter: input.branch_filter ?? "",
      },
    };
  }
  async function request<T>(suffix = "", init: RequestInit = {}) {
    check();
    const payload = await spaceRequest<T>(path + suffix, {
      ...init,
      cache: "no-store",
      signal: stop.signal,
    });
    check();
    return payload;
  }
  function current(item: TriggerRecord) {
    requireValid(uuid.test(item.version) && /^wh_[a-zA-Z0-9_-]+$/.test(item.row.id));
    return {
      suffix: "/" + encodeURIComponent(item.row.id),
      headers: { "If-Match": '"' + item.version + '"' },
    };
  }
  return {
    close() {
      fresh = undefined;
      stop.abort();
    },
    dismiss(id: string) {
      if (fresh?.id === id) fresh = undefined;
    },
    async list() {
      const { triggers } = await request<{ triggers: ServerTrigger[] }>();
      requireValid(
        Array.isArray(triggers) &&
          triggers.every((t) => !t.signing_key) &&
          new Set(triggers.map((t) => t.id)).size === triggers.length,
      );
      return triggers.map(record);
    },
    async remove(item: TriggerRecord) {
      const { suffix, headers } = current(item);
      await request<void>(suffix, { method: "DELETE", headers });
    },
    async save(draft: WebhookTriggerDraft, prior?: TriggerRecord, rotate = false) {
      const { suffix, headers } = prior ? current(prior) : { suffix: "", headers: undefined };
      const body = JSON.stringify({
        name: draft.name.trim(),
        channel_id: draft.channelId,
        target_device_id: draft.deviceId,
        prompt_template: draft.prompt.trim(),
        enabled: draft.enabled,
        filters: draft.filters,
        event_types: draft.eventTypes ?? [],
        branch_filter: draft.branchFilter?.trim() ?? "",
        rotate_key: rotate,
      });
      requireValid(!fresh && new TextEncoder().encode(body).length <= 64 * 1024);
      const result = await request<ServerTrigger>(suffix, {
        method: prior ? "PATCH" : "POST",
        headers,
        body,
      });
      const saved = record(result);
      requireValid(
        (!prior || (prior.row.id === saved.row.id && prior.version !== saved.version)) &&
          saved.row.channelId === draft.channelId &&
          saved.row.deviceId === draft.deviceId &&
          saved.row.enabled === draft.enabled &&
          saved.row.name === draft.name.trim() &&
          saved.row.prompt === draft.prompt.trim(),
      );
      if (!prior || rotate) {
        requireValid(result.signing_key && /^[\da-f]{64}$/.test(result.signing_key));
        fresh = { id: saved.row.id, key: result.signing_key };
      } else requireValid(!result.signing_key);
      return saved;
    },
    async copy(item: TriggerRecord, secret: boolean) {
      check();
      const {
        row: { id },
      } = item;
      requireValid(/^wh_[a-zA-Z0-9_-]+$/.test(id));
      if (secret) {
        requireValid(fresh?.id === id);
        await navigator.clipboard.writeText(fresh.key);
      } else {
        const url = new URL(base);
        requireValid(
          !url.username &&
            !url.password &&
            !url.search &&
            !url.hash &&
            (url.protocol === "https:" ||
              (url.protocol === "http:" &&
                ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname))),
        );
        url.pathname = url.pathname.replace(/\/+$/, "") + "/webhooks/" + encodeURIComponent(id);
        await navigator.clipboard.writeText(url.toString());
      }
      check();
    },
  };
}
