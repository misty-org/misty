import type { PluginJsonValue } from "@plugin-protocol/plugins/workers/plugin-host-api";
import type { PluginHostHandler } from "./types";

const subscriptionsByFrame = new Map<string, Set<string>>();
const sinksByFrame = new Map<string, (event: string, payload: unknown) => void>();

export function getPluginEventSubscriptions(frameId: string): readonly string[] {
  return Array.from(subscriptionsByFrame.get(frameId) ?? []);
}

export function registerPluginEventSink(
  frameId: string,
  send: (event: string, payload: unknown) => void,
): () => void {
  sinksByFrame.set(frameId, send);
  return () => {
    if (sinksByFrame.get(frameId) === send) {
      sinksByFrame.delete(frameId);
    }
  };
}

export function emitPluginHostEvent(event: string, payload: unknown): number {
  let delivered = 0;
  for (const [frameId, events] of subscriptionsByFrame.entries()) {
    if (!events.has(event) && !events.has("*")) continue;
    const sink = sinksByFrame.get(frameId);
    if (!sink) continue;
    try {
      sink(event, payload);
      delivered += 1;
    } catch {
      // Frame sink errors must not disrupt other subscribers.
    }
  }
  return delivered;
}

export function clearPluginEventSubscriptions(frameId: string): void {
  subscriptionsByFrame.delete(frameId);
  sinksByFrame.delete(frameId);
}

export const panelHandlers: Record<
  "plugin.request" | "events.subscribe" | "commands.run",
  PluginHostHandler
> = {
  "plugin.request": async (raw, ctx) => {
    const { name, input, timeoutMs } = raw as {
      name: string;
      input?: PluginJsonValue;
      timeoutMs?: number;
    };
    const output = await ctx.services.invokePluginWorker(ctx.installId, name, input, timeoutMs);
    return { ok: true, value: { output } };
  },

  "events.subscribe": (raw, ctx) => {
    const { event } = raw as { event: string };
    const key = ctx.frameId || ctx.installId;
    let bucket = subscriptionsByFrame.get(key);
    if (!bucket) {
      bucket = new Set();
      subscriptionsByFrame.set(key, bucket);
    }
    bucket.add(event);
    return { ok: true, value: { ok: true } };
  },

  "commands.run": async (raw, ctx) => {
    const { action } = raw as { action: string };
    const ran = await ctx.services.runCommandAction(action);
    if (!ran) {
      return { ok: false, code: "unavailable", error: `Command '${action}' is unavailable.` };
    }
    return { ok: true, value: { ran: true } };
  },
};
