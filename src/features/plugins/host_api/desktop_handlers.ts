import { create } from "zustand";
import { isPluginExternalUrl } from "@plugin-protocol/plugins/workers/plugin-host-api";
import type { PluginHostHandler } from "./types";

export interface PluginStatusBarItem {
  installId: string;
  id: string;
  text?: string;
  icon?: string;
  tone?: string;
  tooltip?: string;
  visible: boolean;
}

interface PluginStatusBarState {
  items: Record<string, PluginStatusBarItem>;
  upsert(item: PluginStatusBarItem): void;
  clearPlugin(installId: string): void;
}

export const usePluginStatusBarStore = create<PluginStatusBarState>((set) => ({
  items: {},
  upsert: (item) =>
    set((state) => ({
      items: {
        ...state.items,
        [`${item.installId}:${item.id}`]: item,
      },
    })),
  clearPlugin: (installId) =>
    set((state) => {
      const next: Record<string, PluginStatusBarItem> = {};
      for (const [k, v] of Object.entries(state.items)) {
        if (v.installId !== installId) next[k] = v;
      }
      return { items: next };
    }),
}));

export const desktopHandlers: Record<
  | "notifications.show"
  | "shell.openExternal"
  | "files.saveAs"
  | "editor.readTypography"
  | "statusBar.update"
  | "appearance.read"
  | "appearance.apply",
  PluginHostHandler
> = {
  "notifications.show": (raw, ctx) => {
    const { title, body } = raw as { title: string; body?: string };
    ctx.services.notify(title, body);
    return { ok: true, value: { delivered: true } };
  },

  "shell.openExternal": async (raw, ctx) => {
    const { url } = raw as { url: string };
    if (!isPluginExternalUrl(url)) {
      return { ok: false, code: "invalid_params", error: "Unsupported external URL scheme." };
    }
    const allowed = await ctx.services.confirm(`${ctx.pluginName} wants to open ${url}.`);
    if (!allowed) {
      return { ok: true, value: { opened: false, reason: "cancelled" } };
    }
    await ctx.services.openExternal(url);
    return { ok: true, value: { opened: true } };
  },

  "files.saveAs": async (raw, ctx) => {
    const { suggestedName, data } = raw as {
      suggestedName?: string;
      mimeType?: string;
      data: string | ArrayBuffer | Uint8Array;
    };
    const payload = data instanceof ArrayBuffer ? new Uint8Array(data) : data;
    const status = await ctx.services.saveAs(suggestedName, payload);
    return { ok: true, value: { status } };
  },

  "editor.readTypography": (_raw, ctx) => {
    return { ok: true, value: ctx.services.readEditorTypography() };
  },

  "statusBar.update": (raw, ctx) => {
    const item = raw as {
      id: string;
      text?: string;
      icon?: string;
      tone?: string;
      tooltip?: string;
      visible?: boolean;
    };
    usePluginStatusBarStore.getState().upsert({
      installId: ctx.installId,
      id: item.id,
      text: item.text,
      icon: item.icon,
      tone: item.tone,
      tooltip: item.tooltip,
      visible: item.visible !== false,
    });
    return { ok: true, value: { ok: true } };
  },

  "appearance.read": async (_raw, ctx) => {
    const value = await ctx.services.readAppearance();
    return { ok: true, value };
  },

  "appearance.apply": async (raw, ctx) => {
    const { expectedRevision, app, terminal } = raw as {
      expectedRevision: string;
      app: string;
      terminal: string;
    };
    const res = await ctx.services.applyAppearance({
      installId: ctx.installId,
      expectedRevision,
      app,
      terminal,
    });
    if (!res.ok) {
      return { ok: false, code: res.code, error: res.error };
    }
    return {
      ok: true,
      value: {
        revision: res.revision,
        themeId: res.themeId,
        mode: res.mode,
        delivery: res.delivery,
      },
    };
  },
};
