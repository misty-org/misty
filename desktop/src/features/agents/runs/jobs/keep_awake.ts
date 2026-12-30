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
const usePower = create<{
  enabled?: boolean;
  status?: AwakeStatus;
  failed: boolean;
}>(() => ({ failed: false }));
let loading: Promise<void> | undefined;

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

async function power(args: { manual?: Exclude<AwakeMode, "auto" | "off"> | "stop" }) {
  try {
    const status = await invoke<AwakeStatus>("power_keep_awake", args);
    usePower.setState({ status, failed: false });
  } catch (error) {
    usePower.setState({ failed: true });
    throw error;
  }
}

// The native side holds the computer awake while an agent works. It reads the saved setting itself,
// so it only has to be told to look again.
export async function setKeepAwakeForAgents(value: boolean): Promise<void> {
  usePower.setState({ enabled: value });
  announceDeviceSetting(scope);
  if (hasTauriInternals()) await power({}).catch(() => undefined);
}

onDeviceSettingChange(scope, () => {
  loading = undefined;
  usePower.setState({ enabled: undefined });
  void loadSetting();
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
