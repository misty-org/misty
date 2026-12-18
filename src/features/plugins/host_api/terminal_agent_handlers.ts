import { pluginResumeKey } from "@plugin-protocol/plugins/workers/plugin-agent-resume-key";
import type { ResumableTuiAgent } from "@plugin-protocol/agent-session/lifecycle/agent-session-resume";
import type { PluginHostHandler } from "./types";

export const terminalAgentHandlers: Record<
  | "terminal.sendText"
  | "terminal.create"
  | "terminal.read"
  | "terminal.list"
  | "terminal.focus"
  | "terminal.close"
  | "agents.list"
  | "agent.launch"
  | "agent.resume"
  | "agent.listSessions",
  PluginHostHandler
> = {
  "terminal.sendText": async (raw, ctx) => {
    const {
      terminalId,
      text,
      enter = false,
    } = raw as {
      terminalId: string;
      text: string;
      enter?: boolean;
    };
    const accepted = await ctx.services.sendTerminalText(terminalId, text, enter);
    return { ok: true, value: { accepted } };
  },

  "terminal.create": async (raw, ctx) => {
    const params = raw as { workspaceId: string; title?: string; command?: string };
    const created = await ctx.services.createTerminal(params);
    return { ok: true, value: created };
  },

  "terminal.read": async (raw, ctx) => {
    const { terminalId, maxLines = 200 } = raw as { terminalId: string; maxLines?: number };
    const res = await ctx.services.readTerminal(terminalId, maxLines);
    return { ok: true, value: res };
  },

  "terminal.list": async (raw, ctx) => {
    const { workspaceId } = raw as { workspaceId: string };
    const res = await ctx.services.listTerminals(workspaceId);
    return { ok: true, value: res };
  },

  "terminal.focus": async (raw, ctx) => {
    const { terminalId } = raw as { terminalId: string };
    const focused = await ctx.services.focusTerminal(terminalId);
    return { ok: true, value: { focused } };
  },

  "terminal.close": async (raw, ctx) => {
    const { terminalId } = raw as { terminalId: string };
    const closed = await ctx.services.closeTerminal(terminalId);
    if (!closed) {
      return { ok: false, code: "unavailable", error: `Terminal '${terminalId}' not found.` };
    }
    return { ok: true, value: { closed: true } };
  },

  "agents.list": async (raw, ctx) => {
    const { workspaceId } = (raw as { workspaceId?: string } | undefined) ?? {};
    const agents = await ctx.services.listAgents(workspaceId);
    return { ok: true, value: { agents } };
  },

  "agent.launch": async (raw, ctx) => {
    const params = raw as { workspaceId: string; agent: string; prompt?: string };
    const res = await ctx.services.launchAgent(params);
    return { ok: true, value: res };
  },

  "agent.resume": async (raw, ctx) => {
    const params = raw as { workspaceId: string; agent: ResumableTuiAgent; sessionId: string };
    if (pluginResumeKey(params.agent) === null) {
      return {
        ok: false,
        code: "invalid_params",
        error: `Agent '${params.agent}' does not support session-id resume.`,
      };
    }
    const res = await ctx.services.resumeAgent(params);
    return { ok: true, value: res };
  },

  "agent.listSessions": async (raw, ctx) => {
    const { workspaceId, limit = 50 } =
      (raw as { workspaceId?: string; limit?: number } | undefined) ?? {};
    const res = await ctx.services.listAgentSessions(workspaceId, limit);
    return { ok: true, value: res };
  },
};
