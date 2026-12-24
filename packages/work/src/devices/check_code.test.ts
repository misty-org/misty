import { createHash } from "node:crypto";
import { describe, expect, it } from "vitest";
import { deviceCheckCode } from "./check_code";

const jkt = (seed: string) => createHash("sha256").update(seed).digest("base64url");

describe("deviceCheckCode", () => {
  it("is the start of a SHA-256 over both keys", () => {
    for (let i = 0; i < 50; i += 1) {
      const [present, background] = [jkt(`present ${i}`), i % 3 ? jkt(`background ${i}`) : ""];
      const hex = createHash("sha256")
        .update(`misty device check v1\n${present}\n${background}`)
        .digest("hex");
      expect(deviceCheckCode(present, background).replaceAll(" ", "")).toBe(hex.slice(0, 16));
    }
  });

  it("is the code misty-agents shows", () => {
    expect(deviceCheckCode("present", "background")).toBe("e917 7975 7fb0 559c");
  });
});
