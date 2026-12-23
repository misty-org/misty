/** Who is in a call, before joining it. */
export function whoIsHere(names: string[]): string {
  const [first, second, third] = names;
  if (names.length === 0) return "No one’s here yet";
  if (names.length === 1) return `${first} is here`;
  if (names.length === 2) return `${first} and ${second} are here`;
  if (names.length === 3) return `${first}, ${second} and ${third} are here`;
  return `${first}, ${second} and ${names.length - 2} others are here`;
}

/** How the call is doing, in a few words. */
export const callLine = (live: boolean, reconnecting: boolean) =>
  reconnecting ? "Reconnecting" : live ? "Voice connected" : "Connecting";

/** What someone in a call is told while it lasts, and what they can do about it. */
export const callNotices = {
  reconnecting: "Reconnecting. Your audio and video come back on their own.",
  audioBlocked: { message: "Call audio was paused by the browser.", action: "Enable audio" },
  handUp: { message: "You’re talking with your hand up.", action: "Lower hand" },
  silentMic: {
    message: "Your microphone isn’t picking anything up.",
    action: "Choose another",
  },
};

/** How loud someone is for this person only. */
export const volumeLevels = [
  { value: 1.5, label: "Volume 150%" },
  { value: 1, label: "Volume 100%" },
  { value: 0.5, label: "Volume 50%" },
  { value: 0.25, label: "Volume 25%" },
];

/** Why the microphone couldn't be used. `hint` is where this device allows it. */
export function microphoneFailure(error: unknown, fallback: string, hint: string): string {
  const name = typeof error === "object" && error && "name" in error ? String(error.name) : "";
  if (name === "NotAllowedError") return `Misty isn’t allowed to use the microphone. ${hint}`;
  if (name === "NotFoundError" || name === "OverconstrainedError")
    return "No microphone was found.";
  if (name === "NotReadableError")
    return "The microphone couldn’t be opened. Another app may be using it.";
  return fallback;
}
