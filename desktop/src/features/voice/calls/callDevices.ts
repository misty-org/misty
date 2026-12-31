import { useCallback, useEffect, useState } from "react";
import { createDeviceSetting } from "@/shared/lib/deviceSetting";
import { useSavedInputDevice, useSavedSpeaker } from "@/shared/lib/audioDevices";
import type { CallAudio, CallDeviceKind } from "@misty/work/calls/callHome";

const normalize = (stored: unknown) => (typeof stored === "string" ? stored.trim() : "");

export const useSavedCallAudio = createDeviceSetting<CallAudio>({
  scope: "call-audio-state",
  defaults: { muted: false, deafened: false },
  normalize: (stored) => {
    const value = (stored ?? {}) as Partial<CallAudio>;
    return { muted: value.muted === true, deafened: value.deafened === true };
  },
});

export const useSavedCamera = createDeviceSetting<string>({
  scope: "call-video-input-device",
  defaults: "",
  normalize,
});

export const savedCallDevice = {
  audioinput: useSavedInputDevice,
  audiooutput: useSavedSpeaker,
  videoinput: useSavedCamera,
} as const;

export interface CallDevice {
  deviceId: string;
  label: string;
}

const fallbackName: Record<CallDeviceKind, string> = {
  audioinput: "Microphone",
  audiooutput: "Speaker",
  videoinput: "Camera",
};

export const canPickSpeaker = () =>
  typeof HTMLMediaElement !== "undefined" && "setSinkId" in HTMLMediaElement.prototype;

let audioAccess: Promise<void> | undefined;

function askForAudioAccess(): Promise<void> {
  audioAccess ??= (async () => {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    for (const track of stream.getTracks()) track.stop();
  })().catch(() => undefined);
  return audioAccess;
}

const hiddenUntilAllowed = (devices: MediaDeviceInfo[], kind: CallDeviceKind) =>
  kind !== "videoinput" &&
  devices.some((device) => device.kind === kind && (!device.deviceId || !device.label));

export function useCallDevices(kind: CallDeviceKind): CallDevice[] {
  const [devices, setDevices] = useState<CallDevice[]>([]);
  const refresh = useCallback(async () => {
    if (!navigator.mediaDevices?.enumerateDevices) return;
    try {
      let all = await navigator.mediaDevices.enumerateDevices();
      if (hiddenUntilAllowed(all, kind) && "getUserMedia" in navigator.mediaDevices) {
        await askForAudioAccess();
        all = await navigator.mediaDevices.enumerateDevices();
      }
      const found = all.filter(
        (device) => device.kind === kind && device.deviceId && device.deviceId !== "default",
      );
      setDevices(
        found.map((device, index) => ({
          deviceId: device.deviceId,
          label: device.label.trim() || `${fallbackName[kind]} ${index + 1}`,
        })),
      );
    } catch {
      setDevices([]);
    }
  }, [kind]);
  useEffect(() => {
    void refresh();
    navigator.mediaDevices?.addEventListener?.("devicechange", refresh);
    return () => navigator.mediaDevices?.removeEventListener?.("devicechange", refresh);
  }, [refresh]);
  return devices;
}

export const useSavedNoiseReduction = createDeviceSetting<boolean>({
  scope: "call-noise-reduction",
  defaults: true,
  normalize: (stored) => stored !== false,
});

export type CallInputMode = "open" | "voice_activity" | "push_to_talk";

export const useSavedInputMode = createDeviceSetting<CallInputMode>({
  scope: "call-input-mode",
  defaults: "open",
  normalize: (stored) =>
    stored === "voice_activity" || stored === "push_to_talk" ? stored : "open",
});

export const useSavedVadThreshold = createDeviceSetting<number>({
  scope: "call-vad-threshold",
  defaults: -45,
  normalize: (stored) => {
    const n = Number(stored);
    return Number.isFinite(n) ? Math.max(-70, Math.min(-10, n)) : -45;
  },
});

export interface CameraBackgroundPref {
  mode: "none" | "blur" | "studio" | "warm" | "image";
  imageDataUrl?: string;
}

export const useSavedCameraBackground = createDeviceSetting<CameraBackgroundPref>({
  scope: "call-camera-background",
  defaults: { mode: "none" },
  normalize: (stored) => {
    const value = (stored ?? {}) as Partial<CameraBackgroundPref>;
    const mode =
      value.mode === "blur" ||
      value.mode === "studio" ||
      value.mode === "warm" ||
      value.mode === "image"
        ? value.mode
        : "none";
    return {
      mode,
      imageDataUrl: typeof value.imageDataUrl === "string" ? value.imageDataUrl : undefined,
    };
  },
});
