import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());

vi.mock("@/native/invoke", () => ({
  invoke: invokeMock,
}));

import {
  createTwilioByoAdapter,
  saveTwilioByoCredentials,
  validateE164,
} from "./phone_adapter";

describe("phone_adapter (Twilio BYO)", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockResolvedValue({
      provider: "twilio",
      connected: true,
      mode: "byo",
      protection: "os-keyring",
    });
  });

  it("validates E.164 phone numbers and stores credentials only in OS keyring", async () => {
    expect(validateE164("+15551234567")).toBe(true);
    expect(validateE164("555-1234")).toBe(false);
    expect(validateE164("+01234567")).toBe(false);

    await expect(
      saveTwilioByoCredentials({
        accountSid: "bad-sid",
        authToken: "tok",
        fromNumber: "+15551234567",
      }),
    ).rejects.toThrow(/Account SID/);

    const sampleSid = "AC" + "0".repeat(32);
    const status = await saveTwilioByoCredentials({
      accountSid: sampleSid,
      authToken: "test-token",
      fromNumber: "+15551234567",
    });
    expect(status.connected).toBe(true);
    expect(invokeMock).toHaveBeenCalledWith("ext_oauth_provider_set_token", {
      provider: "twilio",
      accessToken: JSON.stringify({
        accountSid: sampleSid,
        authToken: "test-token",
        fromNumber: "+15551234567",
      }),
      refreshToken: null,
    });
  });

  it("returns clean unconfigured errors and sends SMS when credentials are provided", async () => {
    const unconfigured = createTwilioByoAdapter();
    await expect(
      unconfigured.sendSms({ to: "+15559990000", body: "Hello" }),
    ).rejects.toThrow(/not configured/);

    const fetchImpl = vi.fn(async () =>
      Response.json({ sid: "SM12345", status: "queued" }),
    ) as unknown as typeof fetch;
    const adapter = createTwilioByoAdapter({
      fetchImpl,
      readCredentials: async () => ({
        accountSid: "AC0123456789abcdef",
        authToken: "tok-1",
        fromNumber: "+15551112222",
      }),
    });

    const sent = await adapter.sendSms({ to: "+15559990000", body: "Build green" });
    expect(sent).toEqual({ sid: "SM12345", status: "queued" });
    expect(fetchImpl).toHaveBeenCalledTimes(1);
  });
});
