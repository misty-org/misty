import { BottomSheet, Button, Notice, Text } from "@misty-ui/mobile";
import { useEffect, useState } from "react";
import { AppState, View } from "react-native";
import { reasonOf } from "@/state/reason";
import { usePhoneCall } from "@/state/callStore";
import { phoneWord } from "@/app/shell/thisPhone";
import {
  canTestMicrophone,
  discardTest,
  finishTest,
  longestTest,
  onTest,
  pauseTest,
  playTest,
  recordTest,
} from "../../../modules/dictation/microphone";

type Phase = "idle" | "asking" | "recording" | "ready" | "playing";

/** Records up to ten seconds and plays them back, so a person hears how they sound before a call. */
export function MicrophoneSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const inCall = usePhoneCall((state) => state.controls !== null);
  return (
    <BottomSheet open={open} onClose={onClose} title="Test microphone">
      {/* A call that begins needs the microphone, so what was going on here ends. */}
      <Test key={String(inCall)} inCall={inCall} />
    </BottomSheet>
  );
}

function Test({ inCall }: { inCall: boolean }) {
  const [phase, setPhase] = useState<Phase>("idle");
  const [left, setLeft] = useState(longestTest);
  const [level, setLevel] = useState(0);
  const [problem, setProblem] = useState<string>();
  const recording = phase === "recording";

  const discard = () => {
    discardTest();
    setPhase("idle");
    setLevel(0);
  };
  useEffect(() => {
    const stop = onTest({
      level: setLevel,
      recorded: (why) => {
        setLevel(0);
        setProblem(why);
        setPhase(why ? "idle" : "ready");
      },
      played: () => setPhase("ready"),
    });
    return () => {
      stop();
      discardTest();
    };
  }, []);
  // Nobody is recorded while they are somewhere else. iOS's question about the microphone only makes Misty inactive.
  useEffect(() => {
    const watching = AppState.addEventListener("change", (state) => {
      if (state !== "background") return;
      discardTest();
      setPhase("idle");
      setLevel(0);
    });
    return () => watching.remove();
  }, []);
  useEffect(() => {
    if (!recording) return;
    const timer = setInterval(() => setLeft((now) => Math.max(0, now - 1)), 1000);
    return () => clearInterval(timer);
  }, [recording]);

  const record = async () => {
    setProblem(undefined);
    setPhase("asking");
    try {
      await recordTest();
      setLeft(longestTest);
      setPhase("recording");
    } catch (reason) {
      setProblem(reasonOf(reason));
      setPhase("idle");
    }
  };
  const play = async () => {
    setPhase("playing");
    try {
      await playTest();
    } catch (reason) {
      setProblem(reasonOf(reason));
      setPhase("ready");
    }
  };
  const words = !canTestMicrophone
    ? "This version of Misty can’t test the microphone. Update Misty, then try again."
    : inCall
      ? "Available after your call ends."
      : recording
        ? `Recording on this ${phoneWord}. ${left} ${left === 1 ? "second" : "seconds"} left.`
        : phase === "asking"
          ? "Waiting for microphone access."
          : `Record up to ${longestTest} seconds and play it back here. Nothing is saved, uploaded or transcribed.`;
  return (
    <View className="gap-4 px-4 pb-3">
      <Text accessibilityLiveRegion="polite" tone="muted">
        {words}
      </Text>
      {problem ? <Notice tone="error" message={problem} /> : null}
      <View
        accessible
        accessibilityRole="progressbar"
        accessibilityLabel="How loud you are"
        accessibilityValue={{ min: 0, max: 100, now: Math.round(level * 100) }}
        className="h-2 overflow-hidden rounded-full bg-control-hover"
      >
        <View style={{ width: `${level * 100}%` }} className="h-full rounded-full bg-state-done" />
      </View>
      {inCall || phase === "idle" || phase === "asking" ? (
        <Button
          size="lg"
          variant="primary"
          label="Record"
          busy={phase === "asking" && !inCall}
          disabled={!canTestMicrophone || inCall}
          onPress={() => void record()}
        />
      ) : recording ? (
        <Button size="lg" variant="primary" label="Stop" onPress={finishTest} />
      ) : (
        <View className="flex-row gap-2">
          <Button size="lg" label="Discard" className="flex-1" onPress={discard} />
          {phase === "playing" ? (
            <Button
              size="lg"
              variant="primary"
              label="Pause"
              className="flex-1"
              onPress={() => {
                pauseTest();
                setPhase("ready");
              }}
            />
          ) : (
            <Button
              size="lg"
              variant="primary"
              label="Play"
              className="flex-1"
              onPress={() => void play()}
            />
          )}
        </View>
      )}
    </View>
  );
}
