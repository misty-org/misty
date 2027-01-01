import { useEffect, useRef, useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { Mic, Square, X } from "lucide-react";
import { Button, IconButton, Text, notify } from "@misty-ui/desktop";
import { whisperServerAPI } from "@features/agents/buddy";
import { draftSpeechOptions } from "@shared/lib/speech";
import { invoke } from "@api/native/invoke";
import { voiceNoteFile } from "@features/agents";
import { spacesAPI } from "@features/spaces/api/api";
import type { MessageAttachment } from "@features/spaces/api/dto/entities";
import { formatVoiceDuration } from "@features/spaces/chat/components/VoiceMessagePlayer";

type RecorderPhase = "idle" | "recording" | "processing";

async function extractWaveformAndDuration(
  blob: Blob,
  fallbackDurationMs: number,
): Promise<{ durationMs: number; waveform: number[] }> {
  const defaultBars = Array.from({ length: 32 }, (_, idx) => 22 + ((idx * 23) % 58));
  try {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return { durationMs: fallbackDurationMs, waveform: defaultBars };
    const ctx = new AudioCtx();
    try {
      const arrayBuf = await blob.arrayBuffer();
      const decoded = await ctx.decodeAudioData(arrayBuf.slice(0));
      const channel = decoded.getChannelData(0);
      const barCount = 32;
      const step = Math.max(1, Math.floor(channel.length / barCount));
      const peaks: number[] = [];
      let maxPeak = 0.01;
      for (let i = 0; i < barCount; i++) {
        let peak = 0;
        const start = i * step;
        const end = Math.min(channel.length, start + step);
        for (let j = start; j < end; j++) {
          const val = Math.abs(channel[j] ?? 0);
          if (val > peak) peak = val;
        }
        if (peak > maxPeak) maxPeak = peak;
        peaks.push(peak);
      }
      const waveform = peaks.map((p) =>
        Math.max(12, Math.min(100, Math.round((p / maxPeak) * 100))),
      );
      const durationMs = Math.max(500, Math.round(decoded.duration * 1000));
      return { durationMs, waveform };
    } finally {
      void ctx.close().catch(() => undefined);
    }
  } catch {
    return { durationMs: Math.max(500, fallbackDurationMs), waveform: defaultBars };
  }
}

export function VoiceMessageRecorder({
  spaceId,
  conversationId,
  disabled,
  onRecorded,
}: {
  spaceId: string;
  conversationId?: string;
  disabled?: boolean;
  onRecorded: (attachment: MessageAttachment, durationMs: number) => void;
}) {
  const [phase, setPhase] = useState<RecorderPhase>("idle");
  const [elapsedMs, setElapsedMs] = useState(0);

  const startedAtRef = useRef<number>(0);
  const timerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const cancelRef = useRef<(() => void) | null>(null);
  const finishRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current) clearInterval(timerRef.current);
      cancelRef.current?.();
    };
  }, []);

  const stopTimer = () => {
    if (timerRef.current) {
      clearInterval(timerRef.current);
      timerRef.current = null;
    }
  };

  const uploadRecordedAudio = async (
    file: File,
    fallbackDurationMs: number,
    transcript: string,
  ) => {
    setPhase("processing");
    try {
      const { durationMs, waveform } = await extractWaveformAndDuration(file, fallbackDurationMs);
      const uploaded = await spacesAPI.uploadLibraryBlob(spaceId, file, file.name, "attachment", {
        conversationId: conversationId || undefined,
      });
      if (!uploaded.attachment) {
        throw new Error("Could not store voice message.");
      }
      const saved = await spacesAPI.updateAttachment(spaceId, uploaded.attachment.id, {
        duration_ms: durationMs,
        waveform,
        transcript: transcript.trim() || undefined,
      });
      onRecorded(saved, durationMs);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not send voice message.",
        tone: "error",
      });
    } finally {
      setPhase("idle");
      setElapsedMs(0);
    }
  };

  const startBrowserMediaRecorder = async () => {
    if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined") {
      notify({ message: "Microphone recording is unavailable here.", tone: "error" });
      return;
    }
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    const mime = MediaRecorder.isTypeSupported("audio/webm;codecs=opus")
      ? "audio/webm;codecs=opus"
      : MediaRecorder.isTypeSupported("audio/mp4")
        ? "audio/mp4"
        : "";
    const recorder = mime
      ? new MediaRecorder(stream, { mimeType: mime })
      : new MediaRecorder(stream);
    const chunks: Blob[] = [];
    let discarded = false;

    recorder.ondataavailable = (event) => {
      if (event.data && event.data.size > 0) chunks.push(event.data);
    };
    recorder.onstop = () => {
      stopTimer();
      for (const track of stream.getTracks()) track.stop();
      cancelRef.current = null;
      finishRef.current = null;
      if (discarded || chunks.length === 0) {
        setPhase("idle");
        setElapsedMs(0);
        return;
      }
      const outMime = recorder.mimeType || "audio/webm";
      const ext = outMime.includes("mp4") ? "m4a" : "webm";
      const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
      const blob = new Blob(chunks, { type: outMime });
      const file = new File([blob], `voice-message-${stamp}.${ext}`, { type: outMime });
      const elapsed = Math.max(500, Date.now() - startedAtRef.current);
      void uploadRecordedAudio(file, elapsed, "");
    };

    cancelRef.current = () => {
      discarded = true;
      if (recorder.state !== "inactive") recorder.stop();
    };
    finishRef.current = () => {
      if (recorder.state !== "inactive") recorder.stop();
    };

    startedAtRef.current = Date.now();
    setElapsedMs(0);
    setPhase("recording");
    recorder.start(250);
    timerRef.current = setInterval(() => {
      const next = Date.now() - startedAtRef.current;
      setElapsedMs(next);
      if (next >= 300_000) finishRef.current?.();
    }, 250);
  };

  const startRecording = async () => {
    if (disabled || phase !== "idle") return;
    try {
      const status = await whisperServerAPI.status(false).catch(() => null);
      const modelId = status
        ? status.installedModels.includes(status.config.model)
          ? status.config.model
          : status.installedModels[0]
        : undefined;

      if (status && status.cliBinaryAvailable && modelId) {
        const speech = draftSpeechOptions(modelId, status.config);
        const ended = new Channel<string>();
        let resolveDecision!: (decision: "finish" | "discard") => void;
        const decision = new Promise<"finish" | "discard">((resolve) => {
          resolveDecision = resolve;
        });
        ended.onmessage = () => resolveDecision("discard");
        await invoke("voice_dictation_start", {
          audio: new Channel<ArrayBuffer>(),
          ended,
        });
        startedAtRef.current = Date.now();
        setElapsedMs(0);
        setPhase("recording");
        cancelRef.current = () => resolveDecision("discard");
        finishRef.current = () => resolveDecision("finish");
        timerRef.current = setInterval(() => {
          const next = Date.now() - startedAtRef.current;
          setElapsedMs(next);
          if (next >= 300_000) finishRef.current?.();
        }, 250);

        const outcome = await decision;
        stopTimer();
        cancelRef.current = null;
        finishRef.current = null;
        const elapsed = Math.max(500, Date.now() - startedAtRef.current);
        if (outcome === "finish") setPhase("processing");
        const stopped = await invoke<{
          transcript: string;
          provider: string;
          audioWavBase64?: string | null;
        }>("voice_dictation_stop", {
          options: {
            mode: outcome === "finish" ? "local" : "discard",
            modelId,
            ...speech,
            includeAudio: outcome === "finish",
          },
        });
        if (outcome !== "finish" || !stopped.audioWavBase64) {
          setPhase("idle");
          setElapsedMs(0);
          return;
        }
        const file = voiceNoteFile(stopped.audioWavBase64);
        await uploadRecordedAudio(file, elapsed, stopped.transcript || "");
        return;
      }

      await startBrowserMediaRecorder();
    } catch (error) {
      stopTimer();
      setPhase("idle");
      setElapsedMs(0);
      notify({
        message: error instanceof Error ? error.message : "Could not access the microphone.",
        tone: "error",
      });
    }
  };

  if (phase === "processing") {
    return (
      <Button type="button" variant="quiet" disabled>
        Sending voice
      </Button>
    );
  }

  if (phase === "recording") {
    return (
      <div className="flex items-center gap-1 rounded-md bg-row-hover px-1.5 py-0.5">
        <span aria-hidden="true" className="size-2 animate-pulse rounded-full bg-danger" />
        <Text size="caption" tone="bright" className="tabular-nums">
          {formatVoiceDuration(elapsedMs)}
        </Text>
        <IconButton label="Cancel voice message" onClick={() => cancelRef.current?.()}>
          <X />
        </IconButton>
        <IconButton label="Send voice message" onClick={() => finishRef.current?.()}>
          <Square />
        </IconButton>
      </div>
    );
  }

  return (
    <IconButton
      label="Record voice message"
      disabled={disabled}
      onClick={() => void startRecording()}
    >
      <Mic />
    </IconButton>
  );
}
