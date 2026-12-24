import { PermissionsAndroid } from "react-native";
import { nativeModule } from "../native";

type Native = {
  addListener(event: "level", heard: (now: { level: number }) => void): { remove(): void };
  addListener(event: "recorded", heard: (now: { problem: string | null }) => void): { remove(): void };
  addListener(event: "played", heard: () => void): { remove(): void };
  record(): Promise<void>;
  finish(): void;
  play(): Promise<void>;
  pause(): void;
  discard(): void;
};

const native = nativeModule<Native>("MistyMicrophone");

/** False in an app that was built before the test was added to it. */
export const canTestMicrophone = Boolean(native);
/** The phone stops by itself after this many seconds. */
export const longestTest = 10;

/** Records a few seconds, on the phone alone. `finishTest` ends it, and `discardTest` takes the recording away. */
export async function recordTest() {
  if (!native) throw new Error("This version of Misty can't test the microphone. Update Misty, then try again.");
  if (process.env.EXPO_OS === "android") {
    const answer = await PermissionsAndroid.request(PermissionsAndroid.PERMISSIONS.RECORD_AUDIO!);
    if (answer !== PermissionsAndroid.RESULTS.GRANTED) throw new Error("Misty can't use the microphone. Allow it in this phone's settings, then try again.");
  }
  await native.record();
}
export const finishTest = () => native?.finish();
export const playTest = async () => void (await native?.play());
export const pauseTest = () => native?.pause();
export const discardTest = () => native?.discard();

/** `level` is how loud it is now, from 0 to 1. `recorded` says why nothing was recorded, if so. */
export function onTest(heard: { level: (level: number) => void; recorded: (problem?: string) => void; played: () => void }) {
  const listeners = native
    ? [
        native.addListener("level", ({ level }) => heard.level(level)),
        native.addListener("recorded", ({ problem }) => heard.recorded(problem ?? undefined)),
        native.addListener("played", heard.played),
      ]
    : [];
  return () => listeners.forEach((listener) => listener.remove());
}
