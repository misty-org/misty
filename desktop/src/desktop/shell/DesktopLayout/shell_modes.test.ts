import { describe, expect, it } from "vitest";
import { pageOfRoute } from "@/features/app-windows/tabs/pages";
import { dedicatedMode } from "./shell_modes";

describe("shell_modes", () => {
  it("resolves /hub and trailing-slash /work routes to workbench", () => {
    expect(dedicatedMode("/hub")).toBe("workbench");
    expect(dedicatedMode("/hub?tab=mcp")).toBe("workbench");
    expect(dedicatedMode("/work/")).toBe("workbench");
    expect(dedicatedMode("/files")).toBe("workbench");
  });

  it("keeps Social threads in Social mode and page", () => {
    const socialThread = "/spaces/team/social/misty?conversation=c1&thread=root1";
    expect(dedicatedMode(socialThread)).toBe("humans");
    expect(pageOfRoute(socialThread)).toBe("chats");
    expect(dedicatedMode("/chats?thread=root1")).toBe("humans");
    expect(pageOfRoute("/chats?thread=root1")).toBe("chats");
  });
});
