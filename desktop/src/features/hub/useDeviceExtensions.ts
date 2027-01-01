import { useCallback, useEffect, useMemo, useState } from "react";
import type {
  ExtensionChange,
  ExtensionRequests,
  ListedExtension,
  ScannedExtensionRepo,
} from "@misty/agent-kit/extensions/extensionRequests";
import { askApp } from "@misty/agent-kit/host/appRequests";
import type { UnifiedDevice } from "@features/account";
import type { ExtensionHub, UnifiedExtensionItem } from "./extensionItems";
import { reportError, useDeviceAnswer } from "./hubDevice";

type Listed = ExtensionRequests["extensions.list"]["answer"];

/** How often a sign-in that waits on that computer is asked about. */
const SIGN_IN_CHECK_MS = 5_000;
const nothing: Listed = { items: [], bots: [], repos: [] };

export interface DeviceExtensions extends ExtensionHub {
  line?: string;
  loading: boolean;
  readOnly: boolean;
  /** Turns a server on or off in its agent's own file on that computer. */
  turnServer(id: string, on: boolean): void;
}

/** Another computer's skills and MCP servers. Every change is made there, and then read again. */
export function useDeviceExtensions(device: UnifiedDevice): DeviceExtensions {
  const { data, line, loading, readOnly, reload, set } = useDeviceAnswer<Listed>(
    device,
    "extensions",
    () => askApp(device.id, "extensions.list", {}),
  );
  const [busyId, setBusyId] = useState<string | null>(null);

  const change = useCallback(
    async (id: string, what: ExtensionChange) => {
      setBusyId(id);
      try {
        await askApp(device.id, "extensions.change", { id, change: what });
      } catch (cause) {
        reportError(cause);
      }
      await reload();
      setBusyId(null);
    },
    [device.id, reload],
  );

  const waiting = Boolean(data?.items.some((item) => item.signIn?.waiting)) && !readOnly;
  useEffect(() => {
    if (!waiting) return;
    const timer = setInterval(() => void reload(), SIGN_IN_CHECK_MS);
    return () => clearInterval(timer);
  }, [waiting, reload]);

  const items = useMemo<UnifiedExtensionItem[]>(() => {
    const withActions = (item: ListedExtension): UnifiedExtensionItem => ({
      ...item,
      onPrimaryAction: () => change(item.id, { installed: true }),
      onUpdate: item.hasUpdate ? () => change(item.id, { updated: true }) : undefined,
      onUninstall: item.removable ? () => change(item.id, { installed: false }) : undefined,
    });
    return (data ?? nothing).items.map(withActions);
  }, [data, change]);

  const refresh = async () => {
    if (readOnly) return void (await reload());
    try {
      set(await askApp(device.id, "extensions.list", { updates: true }));
    } catch (cause) {
      reportError(cause);
    }
  };
  const addRepo = async ({ url, commit }: ScannedExtensionRepo) => {
    await askApp(device.id, "extensions.repo.save", { url, commit });
    await reload();
  };
  const removeRepo = (url: string) =>
    void askApp(device.id, "extensions.repo.remove", { url })
      .catch(reportError)
      .then(() => reload());

  return {
    items,
    bots: (data ?? nothing).bots,
    repos: (data ?? nothing).repos,
    busyId,
    line,
    loading,
    readOnly,
    refresh,
    scanRepo: (url) => askApp(device.id, "extensions.repo.scan", { url }),
    addRepo,
    removeRepo,
    toggleEngine: (id, engine, on) => void change(id, { engine, on }),
    toggleBot: (id, bot, on) => void change(id, { bot, on }),
    turnServer: (id, on) => void change(id, { config: on }),
  };
}
