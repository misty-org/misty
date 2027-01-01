import { useLayoutEffect, useRef, useState } from "react";
import {
  DeviceHub,
  SimulatorPane,
  type DeviceHubProps,
  type HubDevice,
  type SimulatorContext,
} from "@misty-ui/desktop";
import {
  apiSessionInvalidEvent,
  readAPIAccountId,
  readAPISessionGeneration,
  isAPISessionTransitioning,
} from "@api/client/session";
import {
  currentWindowId,
  currentProfile,
  spaceWindow,
  onSpaceWindowSwitch,
  useProfileWindowStore,
} from "@app/windows";
import { hasTauriInternals } from "@shared/platform/tauri";
import {
  simulatorsAPI,
  type SimulatorDevice,
  type SimulatorAction,
} from "@features/account/devices-ui/api/simulatorsApi";
import {
  isPreviewTarget,
  startSimulatorStream,
  streamCapable,
} from "@features/account/devices-ui/api/simulatorStream";
import { checkedAction, deviceRow, localTargets } from "./deviceControls";
import { SimulatorExtraControlsBar } from "./SimulatorSettingsDrawer";

interface HubState {
  devices?: Map<string, SimulatorDevice>;
  selected?: string;
  snapshot?: { source: string; generation: number };
  savedPath?: string;
  refreshing?: boolean;
  orientation?: DeviceHubProps["orientation"];
  pending?: string;
  notice?: string;
  error?: string;
}
const pending: Record<SimulatorAction, string> = {
  boot: "Starting",
  shutdown: "Stopping",
  home: "Opening Home on",
  rotate: "Changing orientation on",
  open_url: "Opening the link on",
  launch_app: "Launching the app on",
  live_screenshot: "Capturing a snapshot from",
  screenshot: "Saving a screenshot from",
  tap: "Sending a tap to",
  swipe: "Sending a swipe to",
};
function failure(error: unknown) {
  return (
    (error instanceof Error ? error.message : typeof error === "string" ? error : "").trim() ||
    "The device tool did not respond. Refresh devices and try again."
  );
}
function scope() {
  return JSON.stringify([
    readAPIAccountId(),
    readAPISessionGeneration(),
    currentWindowId(),
    currentProfile().id,
    spaceWindow().key,
  ]);
}

export function DeviceHubSection() {
  return <DeviceController />;
}

export function SimulatorSection({ simulator }: { simulator: SimulatorContext }) {
  return <DeviceController simulator={simulator} />;
}

function DeviceController({ simulator }: { simulator?: SimulatorContext }) {
  const [state, show] = useState<HubState>({});
  const generation = useRef(0);
  const busy = useRef(false);
  const reading = useRef(false);
  const stream = useRef<(() => void) | undefined>(undefined);
  // A pending frame is replaceable. A person must be able to touch the
  // device, pause, or switch targets even while the host is reading it.
  const cancelFrame = () => {
    if (!reading.current) return;
    reading.current = false;
    generation.current++;
    show((previous) => ({ ...previous, refreshing: false }));
  };
  const owner = useRef("");
  const unavailable = !hasTauriInternals()
    ? "Open the Misty desktop app to discover simulators and connected devices."
    : undefined;
  useLayoutEffect(() => {
    const invalidate = () => {
      stream.current?.();
      stream.current = undefined;
      generation.current += 1;
      reading.current = false;
    };
    const reset = () => {
      invalidate();
      busy.current = false;
      owner.current = "";
      show({});
    };
    const leave = onSpaceWindowSwitch(reset);
    const profile = useProfileWindowStore.subscribe((next, prev) => {
      if (next.profile.id !== prev.profile.id || next.windowId !== prev.windowId) reset();
    });
    window.addEventListener(apiSessionInvalidEvent, reset);
    return () => {
      invalidate();
      owner.current = "";
      leave();
      profile();
      window.removeEventListener(apiSessionInvalidEvent, reset);
    };
  }, []);
  const selected = state.selected ? state.devices?.get(state.selected) : undefined;
  const previewTarget = !!selected && isPreviewTarget(selected);
  const run = async (
    message: string,
    task: (valid: () => boolean) => Promise<HubState>,
    resetOnError = false,
    refreshFrame = false,
  ) => {
    if (
      busy.current ||
      (refreshFrame && reading.current) ||
      unavailable ||
      isAPISessionTransitioning()
    )
      return;
    if (owner.current && owner.current !== scope()) {
      owner.current = "";
      show({ error: "This account changed. Find devices again." });
      return;
    }
    owner.current = scope();
    const ticket = ++generation.current;
    reading.current = refreshFrame;
    busy.current = !refreshFrame;
    const valid = () =>
      ticket === generation.current && owner.current === scope() && !isAPISessionTransitioning();
    show({
      ...state,
      error: undefined,
      notice: undefined,
      pending: refreshFrame ? undefined : message,
      refreshing: refreshFrame,
    });
    try {
      const result = await task(valid);
      if (valid()) show(result);
    } catch (reason) {
      if (valid())
        show({
          ...(resetOnError ? {} : state),
          pending: undefined,
          refreshing: false,
          notice: undefined,
          error: failure(reason),
        });
    } finally {
      if (ticket === generation.current) {
        reading.current = false;
        busy.current = false;
        if (!valid()) {
          owner.current = "";
          show({});
        }
      }
    }
  };
  const discover = async () => {
    const all = await simulatorsAPI.list();
    const devices = localTargets(
      simulator
        ? all.filter(
            (device) =>
              device.platform === "ios_simulator" || device.platform === "android_emulator",
          )
        : all,
    );
    if (!simulator && all.length && !devices.size)
      throw new Error(
        "No supported local targets. This desktop host cannot control remote devices.",
      );
    return devices;
  };
  const open = (row: HubDevice) => {
    if (
      busy.current ||
      unavailable ||
      owner.current !== scope() ||
      !row.booted ||
      !state.devices?.has(row.key)
    )
      return;
    show({ devices: state.devices, selected: row.key });
  };
  const action = (row: HubDevice, command: SimulatorAction, value?: string) => {
    const device = state.devices?.get(row.key);
    const power = command === "boot" || command === "shutdown";
    const navigation = command === "home" || command === "rotate";
    if (navigation && !simulator) return;
    if (simulator && (!device || device.platform.endsWith("_physical"))) return;
    if (!device || owner.current !== scope() || (!power && device !== selected)) return;
    void run(
      `${pending[command]} ${row.name}`,
      async (valid) => {
        const checked = checkedAction(device, command, value);
        const result = await simulatorsAPI.action(
          device.platform,
          device.id,
          command,
          checked,
          device.transportId,
        );
        if (!valid()) return {};
        if (power) {
          try {
            const devices = await discover();
            const started = command === "boot" && devices.get(row.key)?.state === "booted";
            return {
              devices,
              selected: started ? row.key : undefined,
              notice: started
                ? `${row.name} started.`
                : command === "boot"
                  ? "Start requested. Refresh to check its status."
                  : "Stop requested.",
            };
          } catch (reason) {
            return { error: `Power command sent. Could not refresh devices. ${failure(reason)}` };
          }
        }
        const current = {
          devices: state.devices,
          selected: row.key,
          savedPath: state.savedPath,
          orientation: state.orientation,
        };
        if (navigation) {
          if (result !== "ok") throw new Error("Update the desktop app and refresh simulators.");
          if (command === "home") return { ...current, notice: "Home button pressed." };
          if (value !== "landscape_left" && value !== "portrait" && value !== "automatic")
            throw new Error("Unknown simulator orientation.");
          return {
            ...current,
            orientation: value,
            notice:
              value === "automatic"
                ? "Auto-rotate enabled."
                : row.platform === "android"
                  ? "Rotation locked. Use Enable auto-rotate to unlock it."
                  : "Rotation requested.",
          };
        }
        if (command === "live_screenshot") {
          if (!/^data:image\/png;base64,[A-Za-z0-9+/]+=*$/.test(result))
            throw new Error("The device returned an unreadable image.");
          return { ...current, snapshot: { source: result, generation: generation.current } };
        }
        if (command === "screenshot") {
          if (!result?.trim()) throw new Error("The device tool returned no screenshot path.");
          return {
            ...current,
            snapshot: state.snapshot,
            savedPath: result,
            notice: "Screenshot saved in the temporary folder.",
          };
        }
        return {
          ...current,
          notice:
            command === "open_url"
              ? "Link sent to the device."
              : command === "launch_app"
                ? "App launch requested."
                : command === "tap"
                  ? "Tap sent."
                  : "Swipe sent.",
        };
      },
      false,
      (!!simulator || previewTarget) && command === "live_screenshot",
    );
  };
  const onStream: DeviceHubProps["onStream"] =
    simulator?.active !== false && selected && streamCapable(selected) && !unavailable
      ? (frame, fallback) => {
          const identity = owner.current;
          const valid = () =>
            !!identity &&
            identity === owner.current &&
            identity === scope() &&
            !isAPISessionTransitioning();
          if (!valid() || busy.current || reading.current) {
            show({ error: "Find simulators again before starting a preview." });
            return () => {};
          }
          stream.current?.();
          show((state) => ({ ...state, snapshot: undefined, error: undefined, notice: undefined }));
          const stop = startSimulatorStream(selected, {
            valid,
            frame,
            fallback,
            invalidated: () => {
              owner.current = "";
              show({});
            },
            unavailable: () =>
              show((state) => ({
                ...state,
                error: "Preview stopped. Refresh devices to reconnect.",
              })),
          });
          stream.current = stop;
          return () => {
            stop();
            if (stream.current === stop) stream.current = undefined;
          };
        }
      : undefined;
  const onInstallServeSim =
    selected?.platform === "ios_simulator" && selected.serveSimInstalled === false && !unavailable
      ? () => {
          stream.current?.();
          stream.current = undefined;
          void run("Installing serve-sim", async (valid) => {
            const message = await simulatorsAPI.installServeSim();
            if (!valid()) return {};
            const devices = await discover();
            return {
              devices,
              selected: state.selected,
              notice: message || "serve-sim installed.",
            };
          });
        }
      : undefined;
  const props: DeviceHubProps = {
    onStream,
    onInstallServeSim,
    previewTarget,
    unavailable,
    devices: state.devices && Array.from(state.devices.values(), deviceRow),
    selected: selected && deviceRow(selected),
    snapshot: state.snapshot,
    savedPath: state.savedPath,
    pending: state.pending,
    orientation: state.orientation,
    refreshing: state.refreshing,
    onCancelFrame: cancelFrame,
    notice: state.notice,
    error: state.error,
    onDiscover: () =>
      void run("Finding local devices", async () => ({ devices: await discover() }), true),
    onOpen: open,
    onAction: action,
    onBack: () => {
      cancelFrame();
      show({ devices: state.devices });
    },
    onClear: () => {
      cancelFrame();
      show({
        ...state,
        refreshing: false,
        snapshot: undefined,
        error: undefined,
        notice: undefined,
      });
    },
  };
  return (
    <div className="flex h-full min-h-0 flex-1 flex-col overflow-hidden">
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
        {simulator ? (
          <SimulatorPane key={scope()} simulator={simulator} {...props} />
        ) : (
          <DeviceHub key={scope()} {...props} />
        )}
      </div>
      <SimulatorExtraControlsBar
        selected={selected}
        onCloned={() =>
          void run("Finding local devices", async () => ({ devices: await discover() }), true)
        }
      />
    </div>
  );
}
