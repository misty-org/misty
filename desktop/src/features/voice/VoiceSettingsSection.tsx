import { useEffect, useRef, useState } from "react";
import { Upload } from "lucide-react";
import { Button, FileInput, Slider, Text, notify } from "@misty-ui/desktop";
import {
  canPickSpeaker,
  useCallDevices,
  useSavedCamera,
  useSavedCameraBackground,
  useSavedInputMode,
  useSavedNoiseReduction,
  useSavedVadThreshold,
  type CallInputMode,
  type CameraBackgroundPref,
} from "./calls/callDevices";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { DropdownControl, SwitchControl } from "@/features/settings/SettingsControls";
import { useSavedInputDevice, useSavedSpeaker } from "@/shared/lib/audioDevices";
import { buddyHotkeysAPI, type BuddyHotkeyConfig } from "@/native/buddyHotkeys";

const SYSTEM_DEFAULT = "__system_default__";

const toSelectValue = (deviceId: string, devices: { deviceId: string }[]) =>
  deviceId && devices.some((device) => device.deviceId === deviceId) ? deviceId : SYSTEM_DEFAULT;

const fromSelectValue = (value: string) => (value === SYSTEM_DEFAULT ? "" : value);

const isMac = typeof navigator !== "undefined" && navigator.platform.includes("Mac");

const globalPttOptions = [
  { value: "off", label: "Off (Misty window only)" },
  { value: isMac ? "right_option" : "right_alt", label: isMac ? "Right Option" : "Right Alt" },
  { value: "ctrl+shift", label: "Ctrl + Shift" },
  { value: isMac ? "option+shift" : "alt+shift", label: isMac ? "Option + Shift" : "Alt + Shift" },
];

export function VoiceAudioSection() {
  const microphones = useCallDevices("audioinput");
  const speakers = useCallDevices("audiooutput");
  const micId = useSavedInputDevice((state) => state.value);
  const speakerId = useSavedSpeaker((state) => state.value);
  const noiseReduction = useSavedNoiseReduction((state) => state.value);
  const inputMode = useSavedInputMode((state) => state.value);
  const vadThreshold = useSavedVadThreshold((state) => state.value);
  const speakerSupported = canPickSpeaker();

  const [hotkeys, setHotkeys] = useState<BuddyHotkeyConfig | null>(null);
  const [micLevelDb, setMicLevelDb] = useState(-70);

  useEffect(() => {
    let active = true;
    void buddyHotkeysAPI
      .hotkeysGet()
      .then((cfg) => {
        if (active) setHotkeys(cfg);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  // Live microphone level preview while Voice activity mode is active in settings.
  useEffect(() => {
    if (inputMode !== "voice_activity" || !navigator.mediaDevices?.getUserMedia) return;
    let active = true;
    let stream: MediaStream | null = null;
    let audioCtx: AudioContext | null = null;
    let raf = 0;
    void navigator.mediaDevices
      .getUserMedia({ audio: micId ? { deviceId: { ideal: micId } } : true })
      .then((media) => {
        if (!active) {
          media.getTracks().forEach((t) => t.stop());
          return;
        }
        stream = media;
        audioCtx = new AudioContext();
        const source = audioCtx.createMediaStreamSource(media);
        const analyser = audioCtx.createAnalyser();
        analyser.fftSize = 256;
        source.connect(analyser);
        const buf = new Float32Array(analyser.fftSize);
        const sample = () => {
          if (!active) return;
          analyser.getFloatTimeDomainData(buf);
          let sum = 0;
          for (let i = 0; i < buf.length; i++) sum += (buf[i] ?? 0) * (buf[i] ?? 0);
          const rms = Math.sqrt(sum / buf.length);
          const db = rms > 1e-6 ? Math.max(-70, Math.min(0, 20 * Math.log10(rms))) : -70;
          setMicLevelDb(Math.round(db));
          raf = window.requestAnimationFrame(sample);
        };
        sample();
      })
      .catch(() => undefined);
    return () => {
      active = false;
      if (raf) window.cancelAnimationFrame(raf);
      stream?.getTracks().forEach((t) => t.stop());
      void audioCtx?.close().catch(() => undefined);
    };
  }, [inputMode, micId]);

  const updateGlobalPtt = async (value: string) => {
    if (!hotkeys) return;
    const prev = hotkeys;
    const next = { ...hotkeys, callPttShortcut: value };
    setHotkeys(next);
    try {
      const saved = await buddyHotkeysAPI.hotkeysSet(next);
      setHotkeys(saved);
    } catch {
      setHotkeys(prev);
      notify({ message: "Could not save global Hold-to-talk key.", tone: "error" });
    }
  };

  const micOptions = [
    { value: SYSTEM_DEFAULT, label: "System default" },
    ...microphones.map((device) => ({ value: device.deviceId, label: device.label })),
  ];
  const speakerOptions = [
    { value: SYSTEM_DEFAULT, label: "System default" },
    ...speakers.map((device) => ({ value: device.deviceId, label: device.label })),
  ];

  const meterPercent = Math.max(0, Math.min(100, ((micLevelDb + 70) / 70) * 100));
  const speakingNow = micLevelDb >= vadThreshold;

  return (
    <>
      <Row label="Microphone" description="Input device used in voice channels.">
        <DropdownControl
          value={toSelectValue(micId, microphones)}
          options={micOptions}
          disabled={false}
          onValueChange={(value) => useSavedInputDevice.getState().set(fromSelectValue(value))}
        />
      </Row>
      <Row
        label="Input mode"
        description="Use voice activity to transmit only when speaking, or Hold to talk to start muted."
      >
        <DropdownControl
          value={inputMode}
          options={[
            { value: "open", label: "Open microphone" },
            { value: "voice_activity", label: "Voice activity" },
            { value: "push_to_talk", label: "Hold to talk (start muted)" },
          ]}
          disabled={false}
          onValueChange={(value) => useSavedInputMode.getState().set(value as CallInputMode)}
        />
      </Row>
      {inputMode === "voice_activity" ? (
        <Row
          label="Voice sensitivity"
          description={`Current mic level: ${micLevelDb} dB (opens at ${vadThreshold} dB)`}
        >
          <div className="flex w-60 flex-col gap-1.5">
            <Slider
              aria-label="Voice activity threshold"
              min={-70}
              max={-10}
              step={1}
              value={[vadThreshold]}
              onValueChange={([value]) => {
                if (typeof value === "number") useSavedVadThreshold.getState().set(value);
              }}
            />
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-row-hover">
              <div
                className={
                  speakingNow ? "h-full bg-accent transition-all" : "h-full bg-muted transition-all"
                }
                style={{ width: `${meterPercent}%` }}
              />
            </div>
          </div>
        </Row>
      ) : null}
      {hotkeys ? (
        <Row
          label="System-wide Hold to talk"
          description={
            isMac
              ? "Works while another app is in front. Requires Accessibility permission for Misty in macOS System Settings."
              : "Works while another app is in front."
          }
        >
          <DropdownControl
            value={hotkeys.callPttShortcut || "off"}
            options={globalPttOptions}
            disabled={false}
            onValueChange={(value) => void updateGlobalPtt(value)}
          />
        </Row>
      ) : null}
      {speakerSupported ? (
        <Row label="Speaker" description="Output device used for voice calls.">
          <DropdownControl
            value={toSelectValue(speakerId, speakers)}
            options={speakerOptions}
            disabled={false}
            onValueChange={(value) => useSavedSpeaker.getState().set(fromSelectValue(value))}
          />
        </Row>
      ) : null}
      <Row
        label="Noise reduction"
        description="Filter background noise from your microphone during calls."
      >
        <SwitchControl
          checked={noiseReduction}
          disabled={false}
          onChange={(next) => useSavedNoiseReduction.getState().set(next)}
        />
      </Row>
    </>
  );
}

export function VoiceVideoSection() {
  const cameras = useCallDevices("videoinput");
  const cameraId = useSavedCamera((state) => state.value);
  const bgPref = useSavedCameraBackground((state) => state.value);
  const fileRef = useRef<HTMLInputElement>(null);
  const cameraOptions = [
    { value: SYSTEM_DEFAULT, label: "System default" },
    ...cameras.map((device) => ({ value: device.deviceId, label: device.label })),
  ];

  const handleImagePick = (file: File | undefined) => {
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        useSavedCameraBackground.getState().set({ mode: "image", imageDataUrl: reader.result });
      }
    };
    reader.readAsDataURL(file);
  };

  return (
    <>
      <Row
        label="Camera"
        description="Video input used when sharing your camera in voice channels."
      >
        <DropdownControl
          value={toSelectValue(cameraId, cameras)}
          options={cameraOptions}
          disabled={false}
          onValueChange={(value) => useSavedCamera.getState().set(fromSelectValue(value))}
        />
      </Row>
      <Row
        label="Camera background"
        description="Blur or replace your background locally on this computer during video calls."
      >
        <div className="flex items-center gap-2">
          <DropdownControl
            value={bgPref.mode}
            options={[
              { value: "none", label: "None" },
              { value: "blur", label: "Soft blur" },
              { value: "studio", label: "Studio dark" },
              { value: "warm", label: "Warm gradient" },
              { value: "image", label: "Custom image" },
            ]}
            disabled={false}
            onValueChange={(mode) =>
              useSavedCameraBackground
                .getState()
                .set({ ...bgPref, mode: mode as CameraBackgroundPref["mode"] })
            }
          />
          {bgPref.mode === "image" ? (
            <>
              <FileInput
                ref={fileRef}
                accept="image/*"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  handleImagePick(file);
                }}
              />
              <Button
                type="button"
                variant="secondary"
                size="sm"
                icon={Upload}
                onClick={() => fileRef.current?.click()}
              >
                {bgPref.imageDataUrl ? "Change image" : "Pick image"}
              </Button>
            </>
          ) : null}
        </div>
      </Row>
      {bgPref.mode === "image" && !bgPref.imageDataUrl ? (
        <Text size="caption" tone="muted" className="px-1">
          Choose an image to replace your background.
        </Text>
      ) : null}
    </>
  );
}
