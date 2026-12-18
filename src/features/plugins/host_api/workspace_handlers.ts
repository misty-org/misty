import type { PluginHostHandler } from "./types";

export const workspaceHandlers: Record<
  | "workspace.readContext"
  | "workspace.list"
  | "project.list"
  | "workspace.open"
  | "workspace.rename"
  | "workspace.create"
  | "project.setHidden"
  | "editor.open",
  PluginHostHandler
> = {
  "workspace.readContext": async (_raw, ctx) => {
    const context = await ctx.services.readWorkspaceContext();
    return { ok: true, value: context };
  },

  "workspace.list": async (raw, ctx) => {
    const { includeStatus = false } = (raw as { includeStatus?: boolean } | undefined) ?? {};
    const res = await ctx.services.listWorkspaces(includeStatus);
    return { ok: true, value: res };
  },

  "project.list": async (_raw, ctx) => {
    const res = await ctx.services.listProjects();
    return { ok: true, value: res };
  },

  "workspace.open": async (raw, ctx) => {
    const { workspaceId } = raw as { workspaceId: string };
    const opened = await ctx.services.openWorkspace(workspaceId);
    if (!opened) {
      return { ok: false, code: "unavailable", error: `Workspace '${workspaceId}' not found.` };
    }
    return { ok: true, value: { opened: true } };
  },

  "workspace.rename": async (raw, ctx) => {
    const { workspaceId, name } = raw as { workspaceId: string; name: string };
    const updated = await ctx.services.renameWorkspace(workspaceId, name);
    return { ok: true, value: { name: updated } };
  },

  "workspace.create": async (raw, ctx) => {
    const params = raw as {
      projectId: string;
      hostId?: string;
      name?: string;
      baseBranch?: string;
      agent?: string;
      prompt?: string;
      setup?: "skip";
      open?: boolean;
    };
    if (params.agent && !ctx.hasCapability("agent:launch")) {
      return {
        ok: false,
        code: "capability_denied",
        error: "workspace.create with an agent requires the 'agent:launch' capability.",
      };
    }
    const created = await ctx.services.createWorkspace(params);
    return { ok: true, value: created };
  },

  "project.setHidden": async (raw, ctx) => {
    const { projectId, hostId, hidden } = raw as {
      projectId: string;
      hostId?: string;
      hidden: boolean;
    };
    const res = await ctx.services.setProjectHidden(projectId, hostId, hidden);
    return { ok: true, value: res };
  },

  "editor.open": async (raw, ctx) => {
    const { workspaceId, path } = raw as { workspaceId: string; path: string };
    const opened = await ctx.services.openEditorFile(workspaceId, path);
    if (!opened) {
      return { ok: false, code: "unavailable", error: `Could not open '${path}'.` };
    }
    return { ok: true, value: { opened: true } };
  },
};
