import { afterEach, expect, it } from "vitest";
import { callEncryptionSupported } from "./call_support";

const win = window as unknown as Record<string, unknown>;

afterEach(() => {
  delete win.RTCRtpScriptTransform;
  delete win.RTCRtpSender;
});

it("is supported where the browser offers script transforms", () => {
  win.RTCRtpScriptTransform = class {};
  expect(callEncryptionSupported()).toBe(true);
});

it("is supported where senders offer encoded streams", () => {
  const Sender = class {};
  (Sender.prototype as unknown as Record<string, unknown>).createEncodedStreams = () => undefined;
  win.RTCRtpSender = Sender;
  expect(callEncryptionSupported()).toBe(true);
});

it("is not supported without either", () => {
  expect(callEncryptionSupported()).toBe(false);
  win.RTCRtpSender = class {};
  expect(callEncryptionSupported()).toBe(false);
});
