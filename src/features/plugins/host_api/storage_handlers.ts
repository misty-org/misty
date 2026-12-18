import {
  PLUGIN_STORAGE_KEY_LIMIT,
  PLUGIN_STORAGE_TOTAL_MAX_BYTES,
  PLUGIN_STORAGE_VALUE_MAX_BYTES,
  type PluginJsonValue,
} from "@plugin-protocol/plugins/workers/plugin-host-api";
import type { PluginHostHandler } from "./types";

const utf8Bytes = (value: unknown): number =>
  new TextEncoder().encode(JSON.stringify(value)).byteLength;

export const storageHandlers: Record<
  | "storage.get"
  | "storage.set"
  | "storage.delete"
  | "storage.keys"
  | "secrets.get"
  | "secrets.set"
  | "secrets.delete"
  | "secrets.protection"
  | "settings.get"
  | "settings.set",
  PluginHostHandler
> = {
  "storage.get": (raw, ctx) => {
    const { key } = raw as { key: string };
    const map = ctx.services.storageRead(ctx.installId);
    const value = Object.prototype.hasOwnProperty.call(map, key) ? map[key]! : null;
    return { ok: true, value: { value } };
  },

  "storage.set": (raw, ctx) => {
    const { key, value } = raw as { key: string; value: PluginJsonValue };
    const valueBytes = utf8Bytes(value);
    if (valueBytes > PLUGIN_STORAGE_VALUE_MAX_BYTES) {
      return {
        ok: false,
        code: "too_large",
        error: `Storage value exceeds ${PLUGIN_STORAGE_VALUE_MAX_BYTES} bytes.`,
      };
    }
    const map = { ...ctx.services.storageRead(ctx.installId) };
    const isNewKey = !Object.prototype.hasOwnProperty.call(map, key);
    if (isNewKey && Object.keys(map).length >= PLUGIN_STORAGE_KEY_LIMIT) {
      return {
        ok: false,
        code: "too_large",
        error: `Plugin storage exceeds ${PLUGIN_STORAGE_KEY_LIMIT} keys.`,
      };
    }
    map[key] = value;
    if (utf8Bytes(map) > PLUGIN_STORAGE_TOTAL_MAX_BYTES) {
      return {
        ok: false,
        code: "too_large",
        error: `Plugin storage exceeds ${PLUGIN_STORAGE_TOTAL_MAX_BYTES} bytes total.`,
      };
    }
    ctx.services.storageWrite(ctx.installId, map);
    return { ok: true, value: { ok: true } };
  },

  "storage.delete": (raw, ctx) => {
    const { key } = raw as { key: string };
    const map = { ...ctx.services.storageRead(ctx.installId) };
    delete map[key];
    ctx.services.storageWrite(ctx.installId, map);
    return { ok: true, value: { ok: true } };
  },

  "storage.keys": (_raw, ctx) => {
    const map = ctx.services.storageRead(ctx.installId);
    return { ok: true, value: { keys: Object.keys(map).slice(0, PLUGIN_STORAGE_KEY_LIMIT) } };
  },

  "secrets.get": async (raw, ctx) => {
    const { key } = raw as { key: string };
    const res = await ctx.services.secretGet(ctx.installId, key);
    return { ok: true, value: { value: res.value } };
  },

  "secrets.set": async (raw, ctx) => {
    const { key, value } = raw as { key: string; value: string };
    const res = await ctx.services.secretSet(ctx.installId, key, value);
    if (res.protection === "unavailable") {
      return {
        ok: false,
        code: "unavailable",
        error: "OS keyring is unavailable; cannot store secret.",
      };
    }
    return { ok: true, value: { ok: true } };
  },

  "secrets.delete": async (raw, ctx) => {
    const { key } = raw as { key: string };
    await ctx.services.secretDelete(ctx.installId, key);
    return { ok: true, value: { ok: true } };
  },

  "secrets.protection": async (_raw, ctx) => {
    const status = await ctx.services.secretProtection(ctx.installId);
    return { ok: true, value: { status } };
  },

  "settings.get": (_raw, ctx) => {
    const settings = ctx.services.settingsRead(ctx.installId);
    return { ok: true, value: { settings } };
  },

  "settings.set": (raw, ctx) => {
    const { key, value } = raw as { key: string; value: PluginJsonValue };
    const settings = { ...ctx.services.settingsRead(ctx.installId), [key]: value };
    ctx.services.settingsWrite(ctx.installId, settings);
    return { ok: true, value: { ok: true } };
  },
};
