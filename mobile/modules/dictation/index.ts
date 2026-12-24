import { PermissionsAndroid } from "react-native";
import { nativeModule } from "../native";

type Native = {
  addListener(event: "heard", heard: (now: { words: string }) => void): { remove(): void };
  addListener(event: "ended", ended: (now: { words: string; problem: string | null }) => void): { remove(): void };
  start(): Promise<void>;
  finish(): void;
  cancel(): void;
};

const native = nativeModule<Native>("MistyDictation");

/** False in an app that was built before dictation was added to it. */
export const canDictate = Boolean(native);

export type Dictation = { finish: () => void; cancel: () => void };

/**
 * Writes down what is said, on the phone alone: neither the sound nor the words are sent anywhere. `heard` gets all the
 * words so far, which can still change. `ended` comes once, with the final ones, unless it is cancelled.
 */
export async function dictate(heard: (words: string) => void, ended: (words: string, problem?: string) => void): Promise<Dictation> {
  if (!native) throw new Error("This version of Misty can't take dictation. Update Misty, then try again.");
  if (process.env.EXPO_OS === "android") {
    const answer = await PermissionsAndroid.request(PermissionsAndroid.PERMISSIONS.RECORD_AUDIO!);
    if (answer !== PermissionsAndroid.RESULTS.GRANTED) throw new Error("Misty can't use the microphone. Allow it in this phone's settings, then try again.");
  }
  let over = false;
  const stop = () => {
    over = true;
    listeners.forEach((listener) => listener.remove());
  };
  const listeners = [
    native.addListener("heard", ({ words }) => !over && heard(words)),
    native.addListener("ended", ({ words, problem }) => {
      if (over) return;
      stop();
      ended(words, problem ?? undefined);
    }),
  ];
  try {
    await native.start();
  } catch (cause) {
    stop();
    throw cause;
  }
  return {
    finish: () => native.finish(),
    cancel: () => {
      stop();
      native.cancel();
    },
  };
}
