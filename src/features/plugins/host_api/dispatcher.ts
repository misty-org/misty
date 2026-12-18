import type { PluginHostCallOutcome } from "@plugin-protocol/plugins/frames/plugin-protocol";
import {
  getPluginHostMethodSpec,
  type PluginHostMethodName,
} from "@plugin-protocol/plugins/workers/plugin-host-api";
import { automationHandlers } from "./automation_handlers";
import { desktopHandlers } from "./desktop_handlers";
import { panelHandlers } from "./panel_handlers";
import { storageHandlers } from "./storage_handlers";
import { terminalAgentHandlers } from "./terminal_agent_handlers";
import type { PluginHostContext, PluginHostHandler } from "./types";
import { workspaceHandlers } from "./workspace_handlers";

export const PLUGIN_HOST_HANDLERS: Record<PluginHostMethodName, PluginHostHandler> = {
  ...storageHandlers,
  ...desktopHandlers,
  ...panelHandlers,
  ...workspaceHandlers,
  ...terminalAgentHandlers,
  ...automationHandlers,
};

export async function dispatchPluginHostCall(
  method: string,
  rawParams: unknown,
  ctx: PluginHostContext,
): Promise<PluginHostCallOutcome> {
  const spec = getPluginHostMethodSpec(method);
  if (!spec) {
    return { ok: false, code: "unknown_method", error: `Unknown plugin host method '${method}'.` };
  }
  if (!spec.surfaces.includes(ctx.surface)) {
    return {
      ok: false,
      code: "not_permitted",
      error: `Method '${method}' is not available on the '${ctx.surface}' surface.`,
    };
  }
  if (spec.userActivation === true && !ctx.userActivation) {
    return {
      ok: false,
      code: "not_permitted",
      error: `Method '${method}' requires a fresh user gesture.`,
    };
  }
  if (spec.capability !== null && !ctx.hasCapability(spec.capability)) {
    return {
      ok: false,
      code: "capability_denied",
      error: `Method '${method}' requires granted capability '${spec.capability}'.`,
    };
  }

  const parsedParams = spec.params.safeParse(rawParams);
  if (!parsedParams.success) {
    const issue = parsedParams.error.issues[0];
    return {
      ok: false,
      code: "invalid_params",
      error: issue ? `${issue.path.join(".") || "params"}: ${issue.message}` : "Invalid params.",
    };
  }

  const handler = PLUGIN_HOST_HANDLERS[method as PluginHostMethodName];
  let outcome: PluginHostCallOutcome;
  try {
    outcome = await handler(parsedParams.data, ctx);
  } catch (cause) {
    return {
      ok: false,
      code: "action_failed",
      error: cause instanceof Error ? cause.message : String(cause),
    };
  }

  if (outcome.ok) {
    const checked = spec.result.safeParse(outcome.value);
    if (!checked.success) {
      const issue = checked.error.issues[0];
      return {
        ok: false,
        code: "action_failed",
        error: `Host returned invalid result for '${method}': ${issue?.message ?? "schema mismatch"}`,
      };
    }
    return { ok: true, value: checked.data };
  }

  return outcome;
}
