import { sendQueuedMessage } from "@misty/agent-kit/host/queuedMessages";
import { useDeviceTrust } from "./deviceTrustStore";
import { server, ServerError, signHostProof } from "./server";

/** The server says only a code when it refuses a message. These are the words for what the person can change. */
const refusals: Record<string, (computer: string) => string> = {
  two_factor_required: () => "Turn on two-factor in Settings, under Security, to send messages to your computers.",
  remote_control_off: (computer) => `Remote control is off on ${computer}. Turn it on in its Settings.`,
  computer_offline: (computer) => `${computer} is off. You can write when it is back on.`,
  wrong_computer: () => "This Bot lives on another computer now. Try again.",
};

/** A refusal with a code, said so the person knows what to do about it. */
export function refusalInWords(reason: unknown, computerId: string | null): unknown {
  const words = reason instanceof ServerError && reason.code ? refusals[reason.code] : undefined;
  if (!words || !(reason instanceof ServerError)) return reason;
  const computer = useDeviceTrust.getState().devices.find((device) => device.device_id === computerId);
  return new ServerError(words(computer?.name || "that computer"), reason.status, reason.code);
}

/** Leaves a message for one of the person's computers. */
export async function sendMessage(message: Parameters<typeof sendQueuedMessage>[2]) {
  try {
    return await sendQueuedMessage(server, signHostProof, message);
  } catch (reason) {
    throw refusalInWords(reason, message.computerId);
  }
}
