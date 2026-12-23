import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { create } from "zustand";
import { announceDeviceSetting, onDeviceSettingChange } from "@/shared/lib/device_setting";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";

interface AwakeStatus {
  active: boolean;
  manual: boolean;
  until: number | null;
}

type AwakeMode = "auto" | "off" | "untilQuit" | "minutes15" | "hour" | "hours2";
const scope = "keep-awake-for-agents";
const reasons = new Set<string>();
const usePower = create<{
  enabled?: boolean;
  status?: AwakeStatus;
  failed: boolean;
}>(() => ({ failed: false }));
let loading: Promise<void> | undefined;
let held = false;
let applying: Promise<void> = Promise.resolve();

function loadSetting(): Promise<void> {
  loading ??= aiSurfaceAPI
    .settings()
    .then((result) => {
      if (usePower.getState().enabled === undefined)
        usePower.setState({ enabled: result.settings.keep_awake_for_agents ?? true });
    })
    .catch(() => {
      loading = undefined;
    });
  return loading;
}

async function power(args: {
  hold?: boolean;
  manual?: Exclude<AwakeMode, "auto" | "off"> | "stop";
}) {
  try {
    const status = await invoke<AwakeStatus>("power_keep_awake", args);
    usePower.setState({ status, failed: false });
  } catch (error) {
    usePower.setState({ failed: true });
    throw error;
  }
}

function apply(): Promise<void> {
  applying = applying.then(async () => {
    if (!hasTauriInternals()) return;
    if (usePower.getState().enabled === undefined) await loadSetting();
    const want = usePower.getState().enabled !== false && reasons.size > 0;
    if (want === held) return;
    try {
      await power({ hold: want });
      held = want;
    } catch {
      // A failed sleep assertion must never prevent an agent from running.
    }
  });
  return applying;
}

export function holdAwake(reason: string): Promise<void> {
  reasons.add(reason);
  return apply();
}

export function releaseAwake(reason: string): Promise<void> {
  reasons.delete(reason);
  return apply();
}

export function setKeepAwakeForAgents(value: boolean): Promise<void> {
  usePower.setState({ enabled: value });
  announceDeviceSetting(scope);
  return apply();
}

// A preference saved in a different window must reach the one that owns the running agent.
onDeviceSettingChange(scope, () => {
  loading = undefined;
  usePower.setState({ enabled: undefined });
  void apply();
});

export function useAwakeStatus() {
  const state = usePower();
  useEffect(() => {
    let live = true;
    const stop = listen<AwakeStatus>("misty://keep-awake", ({ payload }) => {
      if (live) usePower.setState({ status: payload, failed: false });
    }).catch(() => undefined);
    void stop.then(() => {
      if (live) void refreshAwakeStatus();
    });
    return () => {
      live = false;
      void stop.then((unlisten) => unlisten?.());
    };
  }, []);
  return state;
}

export async function refreshAwakeStatus() {
  await loadSetting();
  await power({}).catch(() => undefined);
}

export async function changeAwakeMode(mode: AwakeMode) {
  if (mode === "auto" || mode === "off") {
    const enabled = mode === "auto";
    const { settings } = await aiSurfaceAPI.updateKeepAwake(enabled);
    await setKeepAwakeForAgents(settings.keep_awake_for_agents ?? enabled);
    await power({ manual: "stop" });
  } else {
    // A timed hold leaves the saved agent preference untouched.
    await power({ manual: mode });
  }
}

export function watchLocalExecutionForKeepAwake(
  subscribe: (listener: (running: boolean) => void) => () => void,
): () => void {
  const stop = subscribe((running) => void (running ? holdAwake("local") : releaseAwake("local")));
  return () => {
    stop();
    void releaseAwake("local");
  };
}
