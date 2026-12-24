import { AppRegistry } from "react-native";
import { nativeModule } from "../native";

type Native = {
  addListener(event: "small" | "sharing", heard: (now: { on: boolean }) => void): { remove(): void };
  began(name: string): void;
  ended(): void;
  play(file: string): Promise<void>;
  setPicture(on: boolean): Promise<void>;
  /** On iOS alone. */
  askToShare?(): Promise<boolean>;
};

const native = nativeModule<Native>("MistyCalls");
const ios = process.env.EXPO_OS === "ios";

// While this runs, Android lets the app's timers go on behind other apps. The native side ends it with the call.
if (!ios) AppRegistry.registerHeadlessTask("MistyCall", () => () => new Promise(() => undefined));

/** Android keeps a call going behind other apps only while a notification says so. iOS does it by itself. */
export const callBegan = (name: string) => native?.began(name);
export const callEnded = () => native?.ended();

export const playInCall = (file: string) => native?.play(file) ?? Promise.resolve();

/** Whether leaving Misty keeps the call's picture over the other app. On iOS the picture's own view does this. */
export const keepPicture = (on: boolean) => void native?.setPicture(on).catch((error: unknown) => console.warn("The call can't be shown over other apps", error));

/** Misty was made small, or full again. */
export const onSmall = (heard: (on: boolean) => void) => native?.addListener("small", ({ on }) => heard(on));

export const canShareScreen = Boolean(native);

/** How long iOS's sheet may stay open before starting it no longer shares anything. */
const patience = 120_000;

/**
 * Settles once the screen may be recorded: true if it is, false if the person changed their mind. On Android the call
 * asks by itself, so there is nothing to wait for.
 */
export async function screenAllowed(): Promise<boolean> {
  if (!native) throw new Error("This version of Misty can't share the screen. Update Misty, then try again.");
  if (!ios) return true;
  let settle: (on: boolean) => void = () => undefined;
  const answer = new Promise<boolean>((resolve) => (settle = resolve));
  const listener = native.addListener("sharing", ({ on }) => settle(on));
  const timer = setTimeout(() => settle(false), patience);
  try {
    if (!(await native.askToShare?.())) throw new Error("This build of Misty can't share the screen.");
    return await answer;
  } finally {
    clearTimeout(timer);
    listener.remove();
  }
}
