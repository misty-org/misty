import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";

/** A site waiting for the person to let it use something. `id` is its page. */
export interface PermissionAsk {
  id: string;
  askId: string;
  origin: string;
  wants: string[];
}

export type SettingValue = "ask" | "allow" | "block";
export interface SiteSetting {
  name: string;
  value: SettingValue;
}

export const usePermissionAsks = create<{ asks: PermissionAsk[] }>(() => ({ asks: [] }));

const keep = (picks: (ask: PermissionAsk) => boolean) =>
  usePermissionAsks.setState(({ asks }) => ({ asks: asks.filter(picks) }));

export const askedFor = (ask: PermissionAsk) =>
  usePermissionAsks.setState(({ asks }) => ({ asks: [...asks, ask] }));
export const askEnded = (askId: string) => keep((ask) => ask.askId !== askId);
export const forgetAsks = (view: string) => keep((ask) => ask.id !== view);

export function answerAsk(askId: string, answer: "allow" | "block" | "dismiss") {
  askEnded(askId);
  void invoke("browser_permission_answer", { askId, answer }).catch(() => undefined);
}

const abilities: Record<string, string> = {
  camera: "use your camera",
  microphone: "use your microphone",
  screen: "see your screen",
  location: "know your location",
  notifications: "send you notifications",
  clipboard: "read what you copied",
  midi: "use your MIDI devices",
  downloads: "download several files",
  storage: "use what it saved while you were on other sites",
};

export function askTitle({ origin, wants }: PermissionAsk): string {
  const list = new Intl.ListFormat("en").format(wants.map((want) => abilities[want] ?? want));
  return `${siteName(origin)} wants to ${list}`;
}

export function siteName(origin: string): string {
  try {
    const url = new URL(origin);
    return url.protocol === "https:" ? url.host : url.origin;
  } catch {
    return origin;
  }
}

export const listSiteSettings = (view: string) =>
  invoke<SiteSetting[]>("browser_site_settings", { tabId: view });
export const setSiteSetting = (view: string, origin: string, name: string, value: SettingValue) =>
  invoke("browser_site_setting_set", { tabId: view, origin, name, value });
export const clearSiteData = (view: string, origin: string) =>
  invoke("browser_site_data_clear", { tabId: view, origin });
