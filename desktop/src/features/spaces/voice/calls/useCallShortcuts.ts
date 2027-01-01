import { useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { LocalAudioTrack, LocalVideoTrack, Track } from "livekit-client";
import { useShortcutHandler } from "@features/settings/shortcuts";
import { useCallStore } from "@misty/live/calls/callStore";
import type { CallControls } from "@misty/live/calls/callTypes";
import { useSavedCameraBackground, useSavedInputMode, useSavedVadThreshold } from "./callDevices";
import { createCameraBackgroundProcessor } from "./cameraBackground";

export function useCallShortcuts(controls: CallControls, live: boolean) {
  const current = useRef(controls);
  current.current = controls;
  const holding = useRef<(() => void) | null>(null);
  const inputMode = useSavedInputMode((state) => state.value);
  const vadThreshold = useSavedVadThreshold((state) => state.value);
  const bgPref = useSavedCameraBackground((state) => state.value);

  // Start muted when entering a call in Hold-to-talk mode.
  const appliedPttStart = useRef(false);
  useEffect(() => {
    if (!live) {
      appliedPttStart.current = false;
      return;
    }
    if (inputMode === "push_to_talk" && !appliedPttStart.current) {
      appliedPttStart.current = true;
      useCallStore.getState().mic?.set(false);
    }
  }, [live, inputMode]);

  // System-wide Hold-to-talk via native Tauri hotkey monitor (works while another app is in front).
  useEffect(() => {
    if (!live) return;
    let unlisten: (() => void) | undefined;
    let active = true;
    void listen<{ pressed?: boolean }>("misty://call-ptt", (event) => {
      if (!active) return;
      const pressed = Boolean(event.payload?.pressed);
      useCallStore.getState().mic?.set(pressed);
    })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, [live]);

  // Voice-activity sensitivity gate over the active microphone track.
  useEffect(() => {
    const room = controls.room;
    if (!live || !room || inputMode !== "voice_activity") return;
    const pub = room.localParticipant.getTrackPublication(Track.Source.Microphone);
    const track = pub?.track;
    if (!(track instanceof LocalAudioTrack)) return;
    const mediaTrack = track.mediaStreamTrack;
    if (!mediaTrack) return;

    let stopped = false;
    let ctx: AudioContext | null = null;
    let timer = 0;
    let holdUntil = 0;

    try {
      ctx = new AudioContext();
      const source = ctx.createMediaStreamSource(new MediaStream([mediaTrack.clone()]));
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 256;
      source.connect(analyser);
      const buf = new Float32Array(analyser.fftSize);
      timer = window.setInterval(() => {
        if (stopped) return;
        analyser.getFloatTimeDomainData(buf);
        let sum = 0;
        for (let i = 0; i < buf.length; i++) sum += (buf[i] ?? 0) * (buf[i] ?? 0);
        const rms = Math.sqrt(sum / buf.length);
        const db = rms > 1e-6 ? 20 * Math.log10(rms) : -100;
        const now = Date.now();
        if (db >= vadThreshold) holdUntil = now + 350;
        const gateOpen = now <= holdUntil;
        if (mediaTrack.enabled !== gateOpen) {
          mediaTrack.enabled = gateOpen;
        }
      }, 60);
    } catch {
      // AudioContext unavailable
    }

    return () => {
      stopped = true;
      if (timer) window.clearInterval(timer);
      mediaTrack.enabled = true;
      void ctx?.close().catch(() => undefined);
    };
  }, [live, controls.room, controls.micOn, inputMode, vadThreshold]);

  // On-device camera background blur / virtual backdrop processor.
  useEffect(() => {
    const room = controls.room;
    if (!live || !room || !controls.cameraOn) return;
    const pub = room.localParticipant.getTrackPublication(Track.Source.Camera);
    const track = pub?.track;
    if (!(track instanceof LocalVideoTrack)) return;

    if (bgPref.mode === "none") {
      if (track.getProcessor()) {
        void track.stopProcessor().catch(() => undefined);
      }
      return;
    }

    if (!track.getProcessor()) {
      const processor = createCameraBackgroundProcessor(
        () => useSavedCameraBackground.getState().value,
      );
      void track.setProcessor(processor).catch(() => undefined);
    }
  }, [live, controls.room, controls.cameraOn, bgPref.mode, bgPref.imageDataUrl]);

  useShortcutHandler("call.toggle_mic", () => current.current.toggleMic(), live);
  useShortcutHandler("call.toggle_camera", () => current.current.toggleCamera(), live);
  useShortcutHandler("call.raise_hand", () => current.current.toggleHand(), live);
  useShortcutHandler(
    "call.push_to_talk",
    ({ event }) => {
      if (holding.current || current.current.micOn) return;
      const mic = useCallStore.getState().mic;
      if (!mic) return false;
      mic.set(true);
      const key = event.key;
      const release = (up?: KeyboardEvent) => {
        if (up && up.key !== key) return;
        window.removeEventListener("keyup", release);
        window.removeEventListener("blur", blur);
        holding.current = null;
        useCallStore.getState().mic?.set(false);
      };
      const blur = () => release();
      window.addEventListener("keyup", release);
      window.addEventListener("blur", blur);
      holding.current = blur;
    },
    live,
  );
  useEffect(() => () => holding.current?.(), []);
}
