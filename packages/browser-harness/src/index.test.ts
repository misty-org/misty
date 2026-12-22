import { describe, expect, it } from "vitest";
import { connectMistyBrowser, Session } from "./index.ts";

describe("@misty/browser-harness", () => {
  it("exports Session with typed CDP domains and rejects missing MISTY_CDP_WS_URL", async () => {
    const session = new Session();
    expect(session.domains).toBeDefined();
    expect(typeof (session as any).Page.navigate).toBe("function");
    expect(typeof (session as any).Accessibility.getFullAXTree).toBe("function");
    expect(typeof (session as any).Input.dispatchMouseEvent).toBe("function");

    const prev = process.env.MISTY_CDP_WS_URL;
    delete process.env.MISTY_CDP_WS_URL;
    try {
      await expect(connectMistyBrowser()).rejects.toThrow("MISTY_CDP_WS_URL is not set");
    } finally {
      if (prev !== undefined) process.env.MISTY_CDP_WS_URL = prev;
    }
  });
});
