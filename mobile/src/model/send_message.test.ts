import { expect, it, vi } from "vitest";

const answer = vi.hoisted(() => vi.fn());
vi.mock("./server", () => ({
  server: answer,
  signHostProof: async () => "proof",
  ServerError: class ServerError extends Error {
    constructor(message: string, readonly status: number, readonly code?: string) {
      super(message);
    }
  },
}));
vi.mock("./device_trust_store", () => ({ useDeviceTrust: { getState: () => ({ devices: [{ device_id: "dev_1", name: "Desk Mac" }] }) } }));

import { sendMessage } from "./send_message";
import { ServerError } from "./server";

const send = () => sendMessage({ computerId: "dev_1", op: "conversation.message", args: { session: "sess_1", text: "Hi" } });

it.each([
  ["two_factor_required", "Turn on two-factor in Settings, under Security, to send messages to your computers."],
  ["remote_control_off", "Remote control is off on Desk Mac. Turn it on in its Settings."],
  ["computer_offline", "Desk Mac is off. You can write when it is back on."],
  ["wrong_computer", "This Bot lives on another computer now. Try again."],
])("says what to do about %s", async (code, words) => {
  answer.mockRejectedValueOnce(new ServerError(code, 403, code));
  await expect(send()).rejects.toMatchObject({ message: words, code });
});

it("leaves every other failure as it is", async () => {
  const lost = new ServerError("Misty can't be reached.", 0, "unreachable");
  answer.mockRejectedValueOnce(lost);
  await expect(send()).rejects.toBe(lost);
});
