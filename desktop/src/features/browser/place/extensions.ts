import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import { hasTauriInternals } from "@shared/platform/tauri";
import { addTab, browserStore, useBrowserTabs } from "./browserTabs";

export interface Extension {
  id: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  pinned: boolean;
  running: boolean;
  missing?: boolean;
  canReinstall?: boolean;
  hasAction?: boolean;
  icon: string | null;
  popupPath: string | null;
  optionsPath: string | null;
  permissions: string[];
  hostPermissions: string[];
}

export interface PopupAnchor {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

interface ExtensionsState {
  items: Extension[];
  adding: boolean;
  addingId: string | null;
  /** Downloaded and checked, waiting for the person to agree to what it can do. */
  asking: Extension | null;
  popup: { extension: Extension; options: boolean; anchor: PopupAnchor } | null;
}

export const useExtensions = create<ExtensionsState>(() => ({
  items: [],
  adding: false,
  addingId: null,
  asking: null,
  popup: null,
}));
const set = useExtensions.setState;

useBrowserTabs.subscribe((state, before) => {
  if (state.person !== before.person) set(useExtensions.getInitialState(), true);
});

export const storeAddress = "https://chromewebstore.google.com/";
export const needsRestart = (extension: Extension) =>
  !extension.missing && extension.enabled !== extension.running;

export function extensionAction(extension: Extension) {
  if (extension.missing) return extension.canReinstall ? "Reinstall" : "Manage";
  if (!extension.enabled || !extension.running) return "Manage";
  if (extension.popupPath || extension.hasAction) return "Open";
  return extension.optionsPath ? "Options" : "Manage";
}

const words = (error: unknown, otherwise: string) =>
  typeof error === "string" ? error : error instanceof Error ? error.message : otherwise;
const failed = (error: unknown, otherwise: string) => {
  notify({ message: words(error, otherwise), tone: "error" });
};

let revision = 0;
const changing = new Map<string, number>();

// The native command also broadcasts a change to all windows. Locally, refresh
// once on completion so the permission dialog sees the new state immediately.
async function mutate<T>(store: string, command: string, args: Record<string, unknown>) {
  changing.set(store, (changing.get(store) ?? 0) + 1);
  try {
    const value = await invoke<T>(command, { profileId: store, ...args });
    if (store === browserStore()) await load();
    return value;
  } finally {
    const remaining = (changing.get(store) ?? 1) - 1;
    if (remaining) changing.set(store, remaining);
    else changing.delete(store);
  }
}

async function load() {
  const request = ++revision;
  const store = browserStore();
  if (!hasTauriInternals() || !store) return set({ items: [] });
  const items = await invoke<Extension[]>("browser_extensions_list", { profileId: store });
  if (request === revision && store === browserStore())
    set({ items: items.sort((a, b) => a.name.localeCompare(b.name)) });
}

export { load as loadExtensions };

/** Keeps the list right while a part of the Browser that shows it is open. */
export function useExtensionsLoaded() {
  const person = useBrowserTabs((state) => state.person);
  useEffect(() => {
    void load().catch(() => undefined);
    if (!hasTauriInternals()) return;
    const stop = listen<{ profileId: string }>("misty://browser-extensions", ({ payload }) => {
      if (payload.profileId === browserStore() && !changing.has(payload.profileId))
        void load().catch(() => undefined);
    });
    return () => void stop.then((end) => end()).catch(() => undefined);
  }, [person]);
}

const run = async (command: string, extensionId: string, more: Record<string, unknown> = {}) => {
  const store = browserStore();
  if (!store) return false;
  try {
    await mutate(store, command, { extensionId, ...more });
    return store === browserStore();
  } catch (error) {
    failed(error, "That didn't work. Try again.");
    return false;
  }
};

export const setExtensionOn = (id: string, enabled: boolean) =>
  run("browser_extension_set_enabled", id, { enabled });
export const setExtensionPinned = (id: string, pinned: boolean) =>
  run("browser_extension_set_pinned", id, { pinned });
export const removeExtension = async (id: string) => {
  const item = useExtensions.getState().items.find((extension) => extension.id === id);
  if ((await run("browser_extension_uninstall", id)) && item?.running) {
    notify({ message: `${item.name} removed. Restart Misty to stop the running extension.` });
  }
};

export async function addExtension(storeId: string) {
  const store = browserStore();
  if (!store || useExtensions.getState().adding || useExtensions.getState().asking) return;
  set({ adding: true, addingId: storeId.toLowerCase() });
  try {
    const { id } = await mutate<{ id: string }>(store, "browser_extension_install_web_store", {
      idOrUrl: storeId,
    });
    if (store !== browserStore()) return;
    set({ asking: useExtensions.getState().items.find((item) => item.id === id) ?? null });
  } catch (error) {
    failed(error, "The extension couldn't be added. Try again.");
  } finally {
    if (store === browserStore()) set({ adding: false, addingId: null });
  }
}

export async function answerExtension(agreed: boolean) {
  const { asking } = useExtensions.getState();
  set({ asking: null });
  if (!asking) return;
  if (agreed) {
    if (!(await setExtensionOn(asking.id, true))) return;
    const updated = useExtensions.getState().items.find((item) => item.id === asking.id);
    if (updated) {
      notify({
        message: needsRestart(updated)
          ? `${updated.name} added. Restart Misty to turn it on.`
          : `${updated.name} added.`,
      });
    }
  } else {
    await removeExtension(asking.id);
  }
}

export const restartMisty = () =>
  void invoke("app_relaunch").catch((error: unknown) =>
    failed(error, "Misty couldn't restart. Quit it and open it again."),
  );

export function openExtension(extension: Extension, element: Element | null, options = false) {
  if (options && extension.optionsPath) {
    addTab(`chrome-extension://${extension.id}/${extension.optionsPath.replace(/^\/+/, "")}`);
    return;
  }
  const rect = element?.getBoundingClientRect() ?? new DOMRect(8, 48, 0, 0);
  const { left, top, right, bottom } = rect;
  set({ popup: { extension, options, anchor: { left, top, right, bottom } } });
}
export const closeExtension = () => set({ popup: null });

const everywhere = /^(<all_urls>|(\*|https?):\/\/\*\/.*)$/;

/** What an extension can do, in the words a person would use. */
export function extensionAbilities(extension: Extension): string[] {
  const asked = new Set(extension.permissions);
  const hosts = extension.hostPermissions.filter((host) => !host.startsWith("chrome"));
  const sites = [
    ...new Set(
      hosts.flatMap(
        (host) => /:\/\/(?:\*\.)?([^/*:]+)/.exec(host)?.[1]?.replace(/^www\./, "") ?? [],
      ),
    ),
  ];
  const has = (...names: string[]) => names.some((name) => asked.has(name));
  return [
    hosts.some((host) => everywhere.test(host))
      ? "Read and change everything on every site you visit"
      : sites.length
        ? `Read and change what you see on ${sites.slice(0, 3).join(", ")}${
            sites.length > 3 ? ` and ${sites.length - 3} more` : ""
          }`
        : "",
    has("history") ? "Read and change your browsing history" : "",
    has("tabs", "webNavigation") && !hosts.some((host) => everywhere.test(host))
      ? "See the pages you open"
      : "",
    has("cookies") ? "Read your sign-ins on the sites it works on" : "",
    has("clipboardRead") ? "Read what you copy" : "",
    has("downloads") ? "Manage your downloads" : "",
    has("bookmarks") ? "Read and change your bookmarks" : "",
    has("geolocation") ? "Know where you are" : "",
    has("proxy", "vpnProvider") ? "Control where your traffic goes" : "",
    has("nativeMessaging") ? "Talk to other apps on this computer" : "",
    has("debugger") ? "Control the pages you open completely" : "",
    has("notifications") ? "Show you notifications" : "",
  ].filter(Boolean);
}
