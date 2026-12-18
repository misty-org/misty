import {
  PLUGIN_PROTOCOL_VERSION,
  pluginError,
  pluginFailure,
  pluginOutcomeResponse,
  pluginResult,
  readPluginEnvelope,
  type PluginEnvelope,
  type PluginHostCallOutcome,
  type PluginSurface,
} from "@plugin-protocol/plugins/frames/plugin-protocol";
import { invoke } from "@/shared/platform/native_invoke";

export interface PluginBridgeIncoming {
  kind: "req" | "evt" | "cancel";
  frameId: string;
  installId?: string;
  surface?: PluginSurface;
  id?: number;
  method?: string;
  event?: string;
  params?: unknown;
  payload?: unknown;
  userActivation?: boolean;
  gestureToken?: number;
}

function isSurface(value: unknown): value is PluginSurface {
  return value === "panel" || value === "editor" || value === "worker";
}

export function parseBridgeIncoming(raw: unknown): PluginBridgeIncoming | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Record<string, unknown>;
  const frameId = typeof obj.frameId === "string" ? obj.frameId : "";
  if (!frameId) return null;

  const rawId = obj.id ?? obj.requestId;
  const id = typeof rawId === "number" && Number.isSafeInteger(rawId) && rawId >= 0 ? rawId : undefined;
  const kind = obj.kind === "evt" || obj.kind === "cancel" ? obj.kind : "req";
  const method = typeof obj.method === "string" && obj.method.trim() ? obj.method : undefined;
  const event = typeof obj.event === "string" && obj.event.trim() ? obj.event : method;

  if (kind === "req" && !method) return null;
  if (kind === "evt" && !event) return null;

  return {
    kind,
    frameId,
    installId: typeof obj.installId === "string" ? obj.installId : undefined,
    surface: isSurface(obj.surface) ? obj.surface : undefined,
    id,
    method,
    event,
    params: obj.params,
    payload: obj.payload ?? obj.params,
    userActivation: typeof obj.userActivation === "boolean" ? obj.userActivation : undefined,
    gestureToken: typeof obj.gestureToken === "number" ? obj.gestureToken : undefined,
  };
}

export async function postPluginFrameMessage(
  frameId: string,
  envelope: PluginEnvelope,
): Promise<void> {
  await invoke("plugin_frame_post", { frameId, message: envelope });
}

export async function replyToPluginBridge(
  frameId: string,
  requestId: number,
  outcome: PluginHostCallOutcome,
): Promise<void> {
  const response = pluginOutcomeResponse(requestId, outcome);
  await postPluginFrameMessage(frameId, response);
}

export interface PluginBridgeDispatcherOptions {
  frameId: string;
  onRequest?: (
    req: PluginBridgeIncoming & { kind: "req"; method: string },
  ) => Promise<PluginHostCallOutcome> | PluginHostCallOutcome;
  onEvent?: (evt: PluginBridgeIncoming & { kind: "evt"; event: string }) => void;
  onCancel?: (id: number) => void;
}

export function createPluginBridgeDispatcher(options: PluginBridgeDispatcherOptions) {
  return async (raw: unknown): Promise<void> => {
    const incoming = parseBridgeIncoming(raw);
    if (!incoming || incoming.frameId !== options.frameId) return;

    if (incoming.kind === "cancel") {
      if (incoming.id !== undefined) options.onCancel?.(incoming.id);
      return;
    }

    if (incoming.kind === "evt" && incoming.event) {
      options.onEvent?.({ ...incoming, kind: "evt", event: incoming.event });
      return;
    }

    if (incoming.kind !== "req" || !incoming.method) return;
    let outcome: PluginHostCallOutcome;
    try {
      if (!options.onRequest) {
        outcome = {
          ok: false,
          code: "unavailable",
          error: `No host handler registered for '${incoming.method}'.`,
        };
      } else {
        outcome = await options.onRequest({
          ...incoming,
          kind: "req",
          method: incoming.method,
        });
      }
    } catch (cause) {
      outcome = {
        ok: false,
        code: "action_failed",
        error: cause instanceof Error ? cause.message : String(cause),
      };
    }

    if (incoming.id !== undefined) {
      await replyToPluginBridge(options.frameId, incoming.id, outcome).catch(() => undefined);
    }
  };
}

export {
  PLUGIN_PROTOCOL_VERSION,
  pluginError,
  pluginFailure,
  pluginResult,
  readPluginEnvelope,
};
