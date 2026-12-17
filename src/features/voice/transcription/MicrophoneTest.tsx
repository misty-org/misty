// Local loopback adapted from T3 Code MicrophoneTest.tsx (3230a8a3, MIT © 2026 T3 Tools Inc.).
import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Text } from "@misty/ui";
import { useUserStore } from "@/features/account";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { useCallStore } from "@/features/voice/calls/call_store";
import { useSavedSpeaker } from "@/features/voice/calls/call_devices";
import { useSavedInputDevice } from "@/features/voice/input_device";

const seconds = 10;
type Capture = {
  stream?: MediaStream;
  recorder?: MediaRecorder;
  stop?: ReturnType<typeof setTimeout>;
  tick?: ReturnType<typeof setInterval>;
};
type Phase = "idle" | "requesting" | "recording" | "ready" | "playing";

function release(current: Capture) {
  clearTimeout(current.stop);
  clearInterval(current.tick);
  if (current.recorder?.state === "recording") current.recorder.stop();
  current.stream?.getTracks().forEach((track) => track.stop());
  current.stream = undefined;
}

function LocalLoopback({ microphone, speaker }: { microphone: string; speaker: string }) {
  const [phase, setPhase] = useState<Phase>("idle");
  const [remaining, setRemaining] = useState(seconds);
  const [error, setError] = useState("");
  const capture = useRef<Capture | null>(null);
  const clip = useRef<{ url: string; audio: HTMLAudioElement } | null>(null);
  const playback = useRef(0);

  const clear = useCallback(() => {
    const current = capture.current;
    capture.current = null;
    if (current) release(current);
    const last = clip.current;
    clip.current = null;
    playback.current++;
    if (last) {
      last.audio.pause();
      last.audio.removeAttribute("src");
      URL.revokeObjectURL(last.url);
    }
  }, []);
  const discard = useCallback(() => {
    clear();
    setPhase("idle");
    setError("");
  }, [clear]);

  useEffect(() => {
    const onHidden = () => {
      if (document.hidden) discard();
    };
    window.addEventListener("pagehide", discard);
    document.addEventListener("visibilitychange", onHidden);
    return () => {
      window.removeEventListener("pagehide", discard);
      document.removeEventListener("visibilitychange", onHidden);
      clear();
    };
  }, [clear, discard]);

  const start = async () => {
    if (capture.current || document.hidden) return;
    discard();
    const current: Capture = {};
    capture.current = current;
    setPhase("requesting");
    const fail = (message: string) => {
      if (capture.current !== current) return;
      discard();
      setError(message);
    };
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: microphone ? { deviceId: { exact: microphone } } : true,
      });
      if (capture.current !== current) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }
      current.stream = stream;
      const recorder = new MediaRecorder(stream);
      current.recorder = recorder;
      const parts: Blob[] = [];
      recorder.addEventListener("dataavailable", ({ data }) => {
        if (capture.current === current && data.size) parts.push(data);
      });
      recorder.addEventListener("error", () => fail("Couldn’t record the microphone."));
      for (const track of stream.getAudioTracks()) {
        track.addEventListener("ended", () => fail("The microphone disconnected."), { once: true });
      }
      recorder.addEventListener("stop", () => {
        if (capture.current !== current) return;
        capture.current = null;
        release(current);
        const blob = new Blob(parts, { type: recorder.mimeType });
        try {
          if (!blob.size) throw new Error();
          const audio = new Audio();
          const url = URL.createObjectURL(blob);
          clip.current = { audio, url };
          audio.src = url;
          audio.onended = () => {
            if (clip.current?.audio === audio) setPhase("ready");
          };
          setPhase("ready");
        } catch {
          discard();
          setError("No sound was recorded. Try again.");
        }
      });
      setRemaining(seconds);
      recorder.start();
      setPhase("recording");
      current.tick = setInterval(() => setRemaining((value) => Math.max(0, value - 1)), 1000);
      current.stop = setTimeout(() => release(current), seconds * 1000);
    } catch {
      fail("Check microphone access and the selected input, then try again.");
    }
  };

  const play = async () => {
    const current = clip.current;
    if (!current) return;
    const token = ++playback.current;
    setError("");
    setPhase("playing");
    try {
      if (speaker && typeof current.audio.setSinkId === "function") {
        await current.audio.setSinkId(speaker);
      }
      if (clip.current === current && playback.current === token) await current.audio.play();
    } catch {
      if (clip.current !== current || playback.current !== token) return;
      setError("Couldn’t play the recording. Check the selected speaker.");
      setPhase("ready");
    }
  };
  const supported =
    typeof navigator.mediaDevices?.getUserMedia === "function" &&
    typeof MediaRecorder !== "undefined";
  return (
    <Row
      label="Test microphone"
      description={
        !supported ? (
          "Microphone testing is unavailable on this device."
        ) : error ? (
          <Text bare tone="danger" role="alert">
            {error}
          </Text>
        ) : phase === "recording" ? (
          `Recording locally. ${remaining} seconds left.`
        ) : phase === "requesting" ? (
          "Waiting for microphone access."
        ) : (
          "Record up to 10 seconds and play it back here. Nothing is saved, uploaded or transcribed."
        )
      }
    >
      {phase === "idle" ? (
        <Button disabled={!supported} onClick={() => void start()}>
          Record
        </Button>
      ) : (
        <div className="flex flex-wrap gap-1">
          {phase === "recording" && (
            <Button
              onClick={() => {
                if (capture.current) release(capture.current);
              }}
            >
              Stop
            </Button>
          )}
          {phase === "ready" && <Button onClick={() => void play()}>Play</Button>}
          {phase === "playing" && (
            <Button
              onClick={() => {
                playback.current++;
                clip.current?.audio.pause();
                setPhase("ready");
              }}
            >
              Pause
            </Button>
          )}
          <Button variant="quiet" onClick={discard}>
            {phase === "requesting" ? "Cancel" : "Discard"}
          </Button>
        </div>
      )}
    </Row>
  );
}

export function MicrophoneTest() {
  const account = useUserStore((state) => state.me?.id);
  const inCall = useCallStore((state) => Boolean(state.active));
  const microphone = useSavedInputDevice((state) => state.value);
  const speaker = useSavedSpeaker((state) => state.value);
  if (inCall) {
    return (
      <Row label="Test microphone" description="Available after your call ends.">
        <Button disabled>Record</Button>
      </Row>
    );
  }
  return (
    <LocalLoopback
      key={JSON.stringify([account, microphone, speaker])}
      microphone={microphone}
      speaker={speaker}
    />
  );
}
