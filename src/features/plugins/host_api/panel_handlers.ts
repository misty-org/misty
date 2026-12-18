import type { PluginJsonValue } from "@plugin-protocol/plugins/workers/plugin-host-api";
import type { PluginHostHandler } from "./types";

const subscriptionsByFrame = new Map<string, Set<string>>();

export function getPluginEventSubscriptions(frameId: string): readonly string[] {
  return Array.from(subscriptionsByFrame.get(frameId) ?? []);
}

export function clearPluginEventSubscriptions(frameId: string): void {
  subscriptionsByFrame.delete(frameId);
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
