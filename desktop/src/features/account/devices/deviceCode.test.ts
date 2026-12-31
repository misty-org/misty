import { describe, expect, it } from "vitest";
import { deviceCodeFromLink, formatDeviceCode, isDeviceCode } from "./deviceCode";

describe("device codes", () => {
  it("reads a typed code in its XXXX-XXXX shape", () => {
    expect(formatDeviceCode("wdjb")).toBe("WDJB");
    expect(formatDeviceCode("wdjbm")).toBe("WDJB-M");
    expect(formatDeviceCode("WDJB-MJHT")).toBe("WDJB-MJHT");
    expect(formatDeviceCode(" wdjb mjht xyz")).toBe("WDJB-MJHT");
  });

  it("keeps the numbers and vowels of a code that confirms a device", () => {
    expect(formatDeviceCode("a7k2m9xe")).toBe("A7K2-M9XE");
    expect(isDeviceCode("A7K2-M9XE")).toBe(true);
  });

  it("takes only a sign-in code from a link", () => {
    expect(deviceCodeFromLink(new URL("misty://device?code=wdjb-mjht"))).toBe("WDJB-MJHT");
    expect(deviceCodeFromLink(new URL("misty://device?code=A7K2-M9XE"))).toBeNull();
    expect(deviceCodeFromLink(new URL("misty://device?code=WDJA-MJHT"))).toBeNull();
  });

  it("keeps only the characters a code is made of", () => {
    expect(formatDeviceCode("I1O-0!")).toBe("");
    expect(formatDeviceCode("WDJB-")).toBe("WDJB");
  });

  it("accepts only a whole code", () => {
    expect(isDeviceCode("WDJB-MJHT")).toBe(true);
    expect(isDeviceCode("WDJB-MJH")).toBe(false);
    expect(isDeviceCode("wdjb-mjht")).toBe(false);
    expect(isDeviceCode("WDJO-MJHT")).toBe(false);
  });
});
