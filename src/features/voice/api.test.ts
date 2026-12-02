import { describe, expect, it, vi } from "vitest";
import { voiceAPI, voiceCleanup, voiceDevice, voiceDeviceId } from "./api";

describe("the voice ports", () => {
  it("keeps the words as they were until cleanup is provided", async () => {
    const body = { text: "um hello", style: "plain", dictionary: [], language: "en" };
    expect(await voiceAPI.cleanup(body)).toEqual({ text: "um hello" });
    const signal = new AbortController().signal;
    const cleanup = vi.fn(async () => ({ text: "Hello." }));
    voiceCleanup.provide(cleanup);
    expect(await voiceAPI.cleanup(body, signal)).toEqual({ text: "Hello." });
    expect(cleanup).toHaveBeenCalledWith(body, signal);
  });

  it("asks for this computer's id once, and again after a failure", async () => {
    const ask = vi.fn().mockRejectedValueOnce(new Error("offline")).mockResolvedValue("device-1");
    voiceDevice.provide(ask);
    await expect(voiceDeviceId()).rejects.toThrow("offline");
    expect(await voiceDeviceId()).toBe("device-1");
    expect(await voiceDeviceId()).toBe("device-1");
    expect(ask).toHaveBeenCalledTimes(2);
  });
});
